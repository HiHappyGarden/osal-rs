/***************************************************************************
 *
 * osal-rs
 * Copyright (C) 2026/2027 Antonio Salsi <passy.linux@zresa.it>
 *
 * This library is free software; you can redistribute it and/or
 * modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 2.1 of the License, or (at your option) any later version.
 *
 * This library is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
 * Lesser General Public License for more details.
 *
 * You should have received a copy of the GNU Lesser General Public
 * License along with this library; if not, see <https://www.gnu.org/licenses/>.
 *
 ***************************************************************************/

//! Tests for the backend-independent items in `osal_rs::traits`: the generic
//! [`RawMutexGuard`] RAII wrapper, the `MutexGuardFn::update` implementations,
//! the `BytesHasLen` blanket impl for arrays, and the plain-data helpers
//! (`ThreadNotification` -> `(u32, u32)`, `ThreadMetadata::default`).
//!
//! Mirrors `osal-rs/tests/std_traits_tests.rs`; keep the two in sync.

extern crate alloc;

use alloc::boxed::Box;
use alloc::string::String;

use osal_rs::os::*;
use osal_rs::utils::{OsalRsBool, Result};
use osal_rs::{log_debug, log_info};

const TAG: &str = "TraitsTests";

/// Leaks a fresh `RawMutex` so it can be handed to `RawMutexGuard`, which
/// requires a `&'static` reference (it is designed for module-level statics).
fn leaked_raw_mutex() -> &'static RawMutex {
    Box::leak(Box::new(RawMutex::new().expect("RawMutex::new")))
}

pub fn test_raw_mutex_guard_acquire() -> Result<()> {
    log_info!(TAG, "Starting test_raw_mutex_guard_acquire");

    let mutex = leaked_raw_mutex();

    {
        let _guard = RawMutexGuard::acquire(mutex)?;
        // Held by this thread; the backing mutex is recursive, so the same
        // thread still sees it as lockable - assert on the unlock side below.
        log_debug!(TAG, "inside RawMutexGuard::acquire critical section");
    }

    // After the guard dropped, the mutex is free again: a fresh lock/unlock
    // round-trip must still succeed.
    assert_eq!(mutex.lock(), OsalRsBool::True);
    assert_eq!(mutex.unlock(), OsalRsBool::True);

    log_info!(TAG, "test_raw_mutex_guard_acquire PASSED");
    Ok(())
}

pub fn test_raw_mutex_guard_acquire_from_isr() -> Result<()> {
    log_info!(TAG, "Starting test_raw_mutex_guard_acquire_from_isr");

    let mutex = leaked_raw_mutex();

    {
        let _guard = RawMutexGuard::acquire_from_isr(mutex)?;
        log_debug!(TAG, "inside RawMutexGuard::acquire_from_isr critical section");
    }

    // The ISR variant must unlock through `unlock_from_isr` on drop, leaving
    // the mutex acquirable again.
    assert_eq!(mutex.lock_from_isr(), OsalRsBool::True);
    assert_eq!(mutex.unlock_from_isr(), OsalRsBool::True);

    log_info!(TAG, "test_raw_mutex_guard_acquire_from_isr PASSED");
    Ok(())
}

pub fn test_raw_mutex_guard_acquire_from_isr_held() -> Result<()> {
    log_info!(TAG, "Starting test_raw_mutex_guard_acquire_from_isr_held");

    let mutex = leaked_raw_mutex();

    {
        // Held by this task: the ISR take must fail without blocking, and
        // the failed attempt must not give the mutex back (that would trip
        // the configASSERT on a mutex a task holds)
        let _held = RawMutexGuard::acquire(mutex)?;
        assert!(RawMutexGuard::acquire_from_isr(mutex).is_err());
    }

    // Released by its holder: acquirable again
    assert!(RawMutexGuard::acquire_from_isr(mutex).is_ok());

    log_info!(TAG, "test_raw_mutex_guard_acquire_from_isr_held PASSED");
    Ok(())
}

pub fn test_raw_mutex_guard_nested() -> Result<()> {
    log_info!(TAG, "Starting test_raw_mutex_guard_nested");

    // The backing mutex is recursive on both backends (FreeRTOS's
    // `xSemaphoreCreateRecursiveMutex`, POSIX's `PTHREAD_MUTEX_RECURSIVE`), so
    // nesting two guards on the same thread is legal and each drop unlocks
    // exactly one level.
    let mutex = leaked_raw_mutex();

    {
        let _outer = RawMutexGuard::acquire(mutex)?;
        {
            let _inner = RawMutexGuard::acquire(mutex)?;
            log_debug!(TAG, "nested RawMutexGuard depth 2");
        }
        log_debug!(TAG, "nested RawMutexGuard depth 1");
    }

    assert_eq!(mutex.lock(), OsalRsBool::True);
    assert_eq!(mutex.unlock(), OsalRsBool::True);

    log_info!(TAG, "test_raw_mutex_guard_nested PASSED");
    Ok(())
}

pub fn test_mutex_guard_update() -> Result<()> {
    log_info!(TAG, "Starting test_mutex_guard_update");

    let mutex = Mutex::new(0u32);

    {
        let mut guard = mutex.lock()?;
        guard.update(&42);
        assert_eq!(*guard, 42);
    }

    {
        let mut guard = mutex.lock_from_isr()?;
        guard.update(&7);
        assert_eq!(*guard, 7);
    }

    // `lock_from_isr_explicit` returns the same guard type, so `update` must
    // behave identically through it.
    {
        let mut guard = mutex.lock_from_isr_explicit()?;
        guard.update(&99);
        assert_eq!(*guard, 99);
    }

    assert_eq!(*mutex.lock()?, 99);

    log_info!(TAG, "test_mutex_guard_update PASSED");
    Ok(())
}

pub fn test_mutex_guard_update_non_copy() -> Result<()> {
    log_info!(TAG, "Starting test_mutex_guard_update_non_copy");

    // `update` clones, so it must also work for heap-allocated payloads.
    let mutex = Mutex::new(String::from("initial"));

    {
        let mut guard = mutex.lock()?;
        guard.update(&String::from("updated"));
        assert_eq!(guard.as_str(), "updated");
    }

    let taken = mutex.into_inner()?;
    log_debug!(TAG, "into_inner: {}", taken);
    assert_eq!(taken, "updated");

    log_info!(TAG, "test_mutex_guard_update_non_copy PASSED");
    Ok(())
}

pub fn test_bytes_has_len_provided_method() -> Result<()> {
    log_info!(TAG, "Starting test_bytes_has_len_provided_method");

    // `is_empty` is a provided method defined purely in terms of `len`, so an
    // implementor only has to supply the latter.
    struct Payload(usize);

    impl BytesHasLen for Payload {
        fn len(&self) -> usize {
            self.0
        }
    }

    assert_eq!(Payload(4).len(), 4);
    assert!(!Payload(4).is_empty());
    assert_eq!(Payload(0).len(), 0);
    assert!(Payload(0).is_empty());

    log_info!(TAG, "test_bytes_has_len_provided_method PASSED");
    Ok(())
}

/// The blanket impl only covers arrays of single-byte elements (`u8`, `i8`,
/// `bool`), where the byte length equals `N`. It does not depend on `serde`.
pub fn test_bytes_has_len_blanket_impl() -> Result<()> {
    log_info!(TAG, "Starting test_bytes_has_len_blanket_impl");

    // Byte length of a single-byte element array is the const generic,
    // independent of the contents.
    let four = [1u8, 2, 3, 4];
    assert_eq!(BytesHasLen::len(&four), 4);
    assert!(!BytesHasLen::is_empty(&four));

    let none: [u8; 0] = [];
    assert_eq!(BytesHasLen::len(&none), 0);
    assert!(BytesHasLen::is_empty(&none));

    assert_eq!(BytesHasLen::len(&[-1i8; 3]), 3);
    assert_eq!(BytesHasLen::len(&[true, false]), 2);

    // Wider element types get no blanket impl, so with `osal_rs::os::*` in
    // scope `.len()` on them still resolves to the slice element count.
    let words = [0u32; 4];
    assert_eq!(words.len(), 4);

    log_info!(TAG, "test_bytes_has_len_blanket_impl PASSED");
    Ok(())
}

pub fn test_thread_notification_into_tuple() -> Result<()> {
    log_info!(TAG, "Starting test_thread_notification_into_tuple");

    // Every variant maps to the (action, value) pair the backends pass down
    // to the OS notify call.
    let cases: [(ThreadNotification, (u32, u32)); 5] = [
        (ThreadNotification::NoAction, (0, 0)),
        (ThreadNotification::SetBits(0b1011), (1, 0b1011)),
        (ThreadNotification::Increment, (2, 0)),
        (ThreadNotification::SetValueWithOverwrite(0xDEAD), (3, 0xDEAD)),
        (ThreadNotification::SetValueWithoutOverwrite(0xBEEF), (4, 0xBEEF)),
    ];

    for (notification, expected) in cases {
        let actual: (u32, u32) = notification.into();
        log_debug!(TAG, "{:?} -> {:?}", notification, actual);
        assert_eq!(actual, expected);
    }

    log_info!(TAG, "test_thread_notification_into_tuple PASSED");
    Ok(())
}

pub fn test_thread_metadata_default() -> Result<()> {
    log_info!(TAG, "Starting test_thread_metadata_default");

    let metadata = ThreadMetadata::default();
    log_debug!(TAG, "default metadata: {:?}", metadata);

    assert_eq!(metadata.name.len(), 0);
    assert_eq!(metadata.stack_depth, 0);
    assert_eq!(metadata.priority, 0);
    assert_eq!(metadata.thread_number, 0);
    assert_eq!(metadata.state, ThreadState::Invalid);
    assert_eq!(metadata.current_priority, 0);
    assert_eq!(metadata.base_priority, 0);
    assert_eq!(metadata.run_time_counter, 0);
    assert_eq!(metadata.stack_high_water_mark, 0);

    // `Clone` must produce an equivalent value.
    let cloned = metadata.clone();
    assert_eq!(cloned.state, metadata.state);
    assert_eq!(cloned.name.len(), metadata.name.len());

    log_info!(TAG, "test_thread_metadata_default PASSED");
    Ok(())
}

pub fn test_thread_state_variants() -> Result<()> {
    log_info!(TAG, "Starting test_thread_state_variants");

    // `ThreadState` is compared by value throughout `System::suspend_all` /
    // `resume_all`, so equality and `Debug` must both behave.
    let states = [
        ThreadState::Running,
        ThreadState::Ready,
        ThreadState::Blocked,
        ThreadState::Suspended,
        ThreadState::Deleted,
        ThreadState::Invalid,
    ];

    for (i, state) in states.iter().enumerate() {
        log_debug!(TAG, "state[{}] = {:?}", i, state);
        assert_eq!(*state, states[i]);
        for (j, other) in states.iter().enumerate() {
            if i != j {
                assert_ne!(*state, *other);
            }
        }
    }

    log_info!(TAG, "test_thread_state_variants PASSED");
    Ok(())
}

pub fn test_to_priority_custom_impl() -> Result<()> {
    log_info!(TAG, "Starting test_to_priority_custom_impl");

    // `ToPriority` is the extension point for application-defined priority
    // enums; `Thread::new_with_to_priority` accepts anything implementing it.
    #[derive(Clone, Copy)]
    enum TaskPriority {
        Low,
        High,
    }

    impl ToPriority for TaskPriority {
        fn to_priority(&self) -> types::UBaseType {
            match self {
                TaskPriority::Low => 1,
                TaskPriority::High => 9,
            }
        }
    }

    assert_eq!(TaskPriority::Low.to_priority(), 1);
    assert_eq!(TaskPriority::High.to_priority(), 9);

    let thread = Thread::new_with_to_priority("prio", 2048, TaskPriority::High);
    log_debug!(TAG, "thread built from ToPriority: {}", thread);

    log_info!(TAG, "test_to_priority_custom_impl PASSED");
    Ok(())
}

pub fn run_all_tests() -> Result<()> {
    log_info!(TAG, "========== Running Traits Tests ==========");
    test_raw_mutex_guard_acquire()?;
    test_raw_mutex_guard_acquire_from_isr()?;
    test_raw_mutex_guard_acquire_from_isr_held()?;
    test_raw_mutex_guard_nested()?;
    test_mutex_guard_update()?;
    test_mutex_guard_update_non_copy()?;
    test_bytes_has_len_provided_method()?;
    test_bytes_has_len_blanket_impl()?;
    test_thread_notification_into_tuple()?;
    test_thread_metadata_default()?;
    test_thread_state_variants()?;
    test_to_priority_custom_impl()?;
    log_info!(TAG, "========== All Traits Tests PASSED ==========");
    Ok(())
}
