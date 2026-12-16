# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

All crates in the workspace (`osal-rs`, `osal-rs-serde`, `osal-rs-serde-derive`,
`osal-rs-build`, `osal-rs-tests`) share a single version number and are released
together.

## [Unreleased]

### Changed

- **Breaking:** `RawMutexGuard::acquire_from_isr` returns `Result<Self>`:
  `Err(Error::MutexLockFailed)` when the mutex is already held. It used to
  ignore the result of `lock_from_isr` and return a guard anyway, whose drop
  then gave back a mutex it never took (on FreeRTOS a `configASSERT` when a
  task holds it, otherwise the holder's lock released under it).
- **Breaking:** `RawMutexGuard::acquire` returns `Result<Self>` too:
  `Err(Error::MutexLockFailed)` when `lock` fails, instead of returning a
  guard that would unlock on drop a mutex it never took. Callers add `?` (or
  handle the error); `let _lock = RawMutexGuard::acquire(m);` still compiles
  but holds the `Result`, so the error would go unnoticed.

## [1.5.0] - 2026-11-13

### Added

- `utils::OnceBox<T>`: lock-free, write-once cell for `static` items, with a
  `const fn new()`. `get_or_try_init` builds the value on first access and
  never blocks: concurrent initializers may each build a value, only one is
  published and the others are dropped (so the initializer must tolerate
  running more than once). Safe across FreeRTOS tasks of different
  priorities, where waiting on a lower-priority initializer could deadlock.
  If the initializer fails the cell stays empty and a later call can retry.
  `get` returns the value without initializing it.
- `OnceBox::swap(&mut self, t)` replaces the stored value (dropping the old
  one) without the allocation race of `get_or_try_init`, and
  `OnceBox::get_mut` gives `&mut T` to an initialized value. Both need
  exclusive access, so they work on owned cells, not on a plain `static`.
- Tests, identical on FreeRTOS and POSIX: `OnceBox` before init, single
  initialization, initializer error and retry, drop of the value, use as a
  `static`, and concurrent initialization from several threads.
- `QueueStreamed::new_from_type(size)` on both backends: the item size is
  taken from `size_of::<T>()` instead of being passed by hand. It only fits
  types whose serialized length (`BytesHasLen::len`) equals their in-memory
  size; a padded struct keeps using `QueueStreamed::new` with the wire length.
- Tests, identical on FreeRTOS and POSIX: `new_from_type` at full capacity
  (FIFO order, overflow rejected) and with zero capacity, and `new` with an
  explicit item size.
- `Bytes::from_str_with_nul`: like `Bytes::from(&str)`, but copies at most
  `SIZE - 1` bytes so the buffer always stays a valid C string. Thread and
  timer names are now built with it on both backends.
- `Bytes` conversions: `From<Vec<u8>>` and `From<&[u8]>` (zero-filled or
  truncated to `SIZE`), `From<&Bytes>` for `&[u8]` (the whole array,
  padding included) and for `&str` (content up to the first `0`).
- Tests, identical on FreeRTOS and POSIX: `Bytes::from_str_with_nul`, full
  buffers without terminator, `Bytes<0>`, the new slice/`Vec` conversions,
  raw pointer constructors, hex helpers on every byte value and on non-ASCII
  input, and truncation of long thread names.

### Changed

- Thread and timer names are truncated to 15 characters (one less than
  before) to leave room for the terminator. Before, a name filling all 16
  bytes was handed to `xTaskCreate`/`xTimerCreate`/`pthread_setname_np`
  without one.
- `Bytes::as_cstr` returns an empty `CStr` when the buffer contains no `0`
  byte, instead of reading past the end of the array.
- `bytes_to_hex_into_slice` no longer allocates (it used `format!` for every
  byte despite being documented as the no-alloc variant).
- `utils` documentation reviewed: every public item has a runnable example,
  and several wrong statements were corrected (`FromStr` pads with zeros, not
  spaces; `MAX_DELAY` example did not use `MAX_DELAY`; `Bytes` has no default
  `SIZE`; the `from_uchar_ptr` example read past its source array).
- Documentation: fixed an unterminated code block in the FreeRTOS
  `Thread::spawn` docs and broken intra-doc links in the FreeRTOS thread and
  timer docs, POSIX `System` and the `utils` module overview.

### Deprecated

- `Bytes::from_str` (inherent): use `Bytes::from(&str)`, `"...".into()` or
  `"...".parse()` instead.

### Fixed

- `Display for Bytes` read past the end of the array when the buffer was
  completely filled (no `0` terminator). It now stops at `SIZE`.
- Log messages filling the whole formatting buffer were passed to
  `printf_on_uart` without a terminator; the buffer is now always
  terminated.
- `hex_to_bytes` and `hex_to_bytes_into_slice` panicked on non-ASCII input
  instead of returning `Error::StringConversionError`.
- `Bytes<0>` panicked (`SIZE - 1` underflow) in the `from_*`, `append*` and
  `as_cstr_mut` methods.
- `sys_log` (and every `log_*!` macro) could hang forever on SMP FreeRTOS
  when two cores logged at the same time: the lock was a plain `static mut`
  flag, so the waiting core could spin on a stale value and never see the
  release (and two tasks could also enter together). It is now an
  `AtomicBool` taken with `compare_exchange`, and a waiter blocks one tick
  with `System::delay` instead of busy-spinning, so a lower-priority holder
  on the same core can still finish. Seen as a hang in
  `test_thread_spawn_simple` on RP2350.
- POSIX `real_time`: the thread priority is now clamped to the range
  accepted by `SCHED_FIFO` (`sched_get_priority_min`..=`sched_get_priority_max`,
  1..=99 on Linux, 15..=47 on macOS). Before, a priority outside it, such as
  the common `0`, made `pthread_create` fail with `EINVAL`.

## [1.4.0] - 2026-10-11

### Added

- POSIX: macOS on Apple Silicon (`aarch64-apple-darwin`) support. The `posix`
  feature alone selects Linux/glibc or macOS from the compilation target;
  any other target fails to build with an explicit error. Thread
  suspend/resume uses `SIGUSR1`/`SIGUSR2` on macOS (Linux keeps using the
  first two application real-time signals).
- POSIX: unit test checking every hand-written FFI type size and constant
  against the platform's C headers (needs a C compiler, `$CC` or `cc`).

### Changed

- POSIX: `ffi.rs` split into a shared part plus `ffi/linux.rs` and
  `ffi/macos.rs`; the four copies of the monotonic timed-wait logic
  (event group, semaphore, queue, thread notifications) now share one
  implementation.
- POSIX: timers no longer use `timer_create`/`SIGALRM`. Each timer's
  background thread now sleeps on a condition variable until the next
  deadline, the same code on Linux and macOS. Creating a `Timer` no longer
  blocks `SIGALRM` in the calling thread, and a one-shot timer can be
  started again after it fired. Auto-reload timers advance from the
  previous deadline (no drift), coalescing missed periods.
- POSIX: thread names are set by the new thread itself (the only way macOS
  allows), and thread stack sizes are rounded up to a whole page.
- `osal-rs-build`: `real_time` is now really enabled automatically for
  POSIX on Linux and macOS targets. It never was before: the build probe
  tested a macro (`USE_SCHED_FIFO`) nothing defined. The POSIX backend no
  longer needs a C compiler at build time.
- POSIX `real_time`: if `pthread_create` with `SCHED_FIFO` is refused with
  `EPERM` (unprivileged Linux processes), the thread is created again
  inheriting the caller's scheduling policy instead of failing.
- `osal-rs-build`: POSIX type sizes come from the target's pointer width
  (`CARGO_CFG_TARGET_POINTER_WIDTH`) instead of the host's `uname`, which
  fixes cross-compilation and macOS (`arm64`), and are always generated even
  if `gcc` is unavailable.

### Fixed

- POSIX: `resume()` sent right after `suspend()` could be lost, leaving the
  thread suspended forever (systematic on macOS). The suspend handler is now
  installed with `sigaction` and runs with the resume signal blocked, so an
  early resume stays pending until `sigsuspend()` picks it up.
- POSIX: dropping the last `Timer` handle while a callback was starting
  could let that callback run after the drop returned. User handles now hold
  an ownership token separate from the shared state; the handle given to
  the callback is borrowed (as documented, and as on FreeRTOS), so the
  last user drop always stops and joins the timer thread.
- POSIX: a thread suspended while holding one of osal-rs's internal locks
  (thread/notification registries, notification slot) deadlocked every
  thread needing that lock, including the `resume()` meant to wake it. Both
  suspend/resume signals are now blocked while those locks are held, so
  the thread parks only after releasing them and a resume sent meanwhile
  is not lost.
- POSIX: the `_from_isr` methods of `EventGroup`, `Queue` and `Semaphore`
  could fail just because another thread held the object's internal mutex
  for a moment (`Error::QueueFull`, or a racy read for
  `EventGroup::get_from_isr`). They now take the mutex with `lock` instead
  of `trylock`; it only guards a few instructions, so the wait is bounded,
  and as on FreeRTOS they fail only for a real reason (deleted object, full
  or empty queue, semaphore not available).
- FreeRTOS test `test_thread_notification_all_actions` failed on FreeRTOS
  V11.2 and later, where `wait_notification` with a zero timeout skips the
  entry clear; the test now waits 1 ms.
- Test `test_system_thread_metadata` failed whenever `real_time` was on: it
  required a non-zero priority from the calling thread, which
  `get_all_thread()` lists although osal-rs did not create it.
- Test `test_system_delay_until_already_past` used a wake time that was not
  actually in the past early in the process, and only passed on Linux by
  a sub-millisecond margin.

## [1.3.0] - 2026-10-04

Contains one breaking change (`BytesHasLen` for arrays, see below) released as
a minor version: it only removes impls that produced wrong buffer sizes.

### Changed

- **Breaking:** the blanket `BytesHasLen` impl for arrays now covers only
  single-byte elements (`[u8; N]`, `[i8; N]`, `[bool; N]`) and no longer
  depends on the `serde` feature. It used to be `impl<T: Serialize> BytesHasLen
  for [T; N]` returning `N`, i.e. the element count rather than the byte
  length: `QueueStreamed<[u16; N]>` (or any wider element) sized its buffer
  too small and every `post` failed with "Serialization error". Such arrays
  now fail to compile instead; wrap them in a struct and implement
  `BytesHasLen` for it. A byte-counting blanket impl was not an option: a
  trait method on `[T; N]` takes precedence over the inherent slice `len()`,
  so it would have silently changed what `array.len()` returns wherever
  `osal_rs::os::*` is imported.
- POSIX: `ThreadFn::wait_notification` applies `bits_to_clear_on_entry` only
  when no notification is already pending, matching FreeRTOS
  (`xTaskGenericNotifyWait`). It used to clear the bits unconditionally, so a
  notification delivered before the wait could come back with bits missing.
  Only callers passing a non-zero `bits_to_clear_on_entry` are affected. The
  parameter documentation now states this on both backends.
- `osal-rs-build`: enabling both the `posix` and `freertos` features is now a
  `compile_error!` with an explicit message, instead of compiling both
  backends' `TypeGenerator` code. The informational build messages
  (generated FreeRTOS types, `FreeRTOSConfig.h` layout) are no longer emitted
  as `cargo:warning`; the missing-`FreeRTOSConfig.h` fallback still is.

### Fixed

- `#[derive(Deserialize)]` on tuple structs now follows the same protocol as
  `#[derive(Serialize)]`: it calls `deserialize_struct_start`/
  `deserialize_struct_end` and reads each field with `deserialize_field` under
  the names `"0"`, `"1"`, ... (it called `T::deserialize` with the struct name
  and skipped start/end). No change with `ByteSerializer`/`ByteDeserializer`,
  whose struct hooks are no-ops; custom (de)serializers that use them can now
  round-trip tuple structs.
- FreeRTOS: `Thread::get_metadata_from_handle` returns `ThreadMetadata::default()`
  (state `Invalid`) for a NULL handle. It passed NULL to `vTaskGetInfo`, which
  resolves it to the calling task, so it reported the *caller's* metadata.
  Matches the POSIX zero-handle guard.
- POSIX: `ThreadFn::delete` is a no-op on a never-spawned thread instead of
  calling `pthread_join` on handle 0 (undefined behaviour, even if glibc
  happens to tolerate it). Matches the FreeRTOS backend.
- `osal-rs-serde` implements `Serialize` for `Vec<T>`. `Deserialize` for
  `Vec<T>` and `Serializer::serialize_vec` already existed, but a struct with
  a `Vec` field could not derive `Serialize`.

### Documentation

- All `osal-rs-serde` and `osal-rs-serde-derive` doctests now run (with the
  `derive` feature): the OSAL queue example uses a stand-in for `osal_rs::os`,
  the custom serializer example is a complete `TextSerializer`, and the derive
  examples round-trip named, tuple and unit structs. Enums, unions and generic
  structs are documented with `compile_fail` doctests.
- The `osal-rs-serde-derive` README is compiled as doctests, every example is
  self-contained, and the "Error Messages" section lists the errors the macros
  actually emit.

### Tests

- `osal-rs-serde`: tuple struct, newtype struct, nested tuple struct and
  `Vec`/`String` round-trips, plus a protocol-symmetry test that records the
  struct hook calls of `Serialize` and `Deserialize`.
- FreeRTOS suite: new `serde_tests` module (with the `serde` feature) running
  the same `osal-rs-serde` checks on target; `test_queue_streamed_tuple_struct`
  sends a derived tuple struct through a real `QueueStreamed`.
- `test_queue_streamed` (both backends) now asserts the fetched message equals
  the posted one; it previously started from the same value and checked
  nothing. `test_queue_streamed_tuple_struct` is mirrored on POSIX.
- Mirrored-suite alignment: `test_thread_null_handle_guards` covers
  `get_metadata_from_handle(null)` on FreeRTOS and `delete()` on an unspawned
  thread on POSIX; `test_mutex_accessors_without_locking` (FreeRTOS) checks the
  `Debug`/`Display` output; `test_async_queue_post_async_parks_until_drained`
  (POSIX) also checks that `post_async` actually waited.
- `test_bytes_has_len_blanket_impl` (both backends) no longer needs `serde`,
  covers `i8`/`bool`, and checks that `[0u32; 4].len()` is still 4 with
  `osal_rs::os::*` in scope.

## [1.2.2] - 2026-10-03

FreeRTOS backend fixes only; the POSIX backend is unchanged.

### Fixed

- `TaskStatus` (the Rust mirror of `TaskStatus_t`) now matches the C layout
  when `FreeRTOSConfig.h` enables optional fields: `pxTopOfStack`/`pxEndOfStack`
  with `configRECORD_STACK_HIGH_ADDRESS == 1`, and `uxCoreAffinityMask` with
  `configUSE_CORE_AFFINITY == 1` on more than one core. The struct was smaller
  than what `uxTaskGetSystemState`/`vTaskGetInfo` write, so they overran the
  buffer and every task after the first was read with shifted fields.
  `osal-rs-build` now reads `FreeRTOSConfig.h` (from `FREERTOS_CONFIG_PATH` or
  `<workspace>/inc/FreeRTOSConfig.h`) and emits the
  `freertos_record_stack_high_address` and `freertos_core_affinity` cfgs; a
  missing file falls back to the FreeRTOS defaults (all off) with a cargo
  warning.
- `Duration::to_ticks` no longer loses the "wait forever" sentinel: the
  conversion saturated to `TickType::MAX` *before* dividing by 1000, so
  `MAX_DELAY` became `TickType::MAX / 1000`. It also truncated the
  milliseconds to `TickType` up front, wrapping long durations into short ones.
  The arithmetic is now done in `u128` and clamped only at the end.
- `Duration::ticks` (tick → `Duration`) widens to `u64` before multiplying, so
  a large tick count no longer comes back as a shorter delay.
- `QueueStreamed` `fetch`/`fetch_from_isr`/`post`/`post_from_isr` allocated
  their byte buffer with `Vec::with_capacity`, i.e. a zero-length slice, so
  nothing was actually copied in or out of the queue. They now use a
  zero-filled buffer of the message size.
- With the `serde` feature, `QueueStreamed::fetch`/`fetch_from_isr` called
  `to_bytes` on the received buffer instead of deserializing it with
  `from_bytes`, so the received message was never written to `buffer`. The
  `post` error message now reads "Serialization error".
- `ThreadFn::get_metadata` delegates to `Thread::get_metadata`, which reports
  the parameters passed to `new()` for a thread that has not been spawned yet.
  It called `vTaskGetInfo` with the NULL handle, which FreeRTOS resolves to the
  current task, returning the *caller's* metadata. Matches the POSIX backend.

### Tests

- `test_system_thread_metadata` accepts priority 0 for the idle tasks (one
  per core on SMP).
- `test_async_queue_post_async_parks_until_drained` sets its flag before the
  consumer's `fetch` (the woken waiter preempts the consumer, so setting it
  afterwards raced) and also checks that `post_async` actually waited.
- `test_thread_notification_all_actions` matches the kernel's behaviour:
  `bits_to_clear_on_entry` is skipped when a notification is already pending.
- The FreeRTOS test suite prints its output with `println!` instead of
  `log_info!`.

## [1.2.1] - 2026-09-12

### Added

- `Error<'a>` implements `core::error::Error`, so it can be boxed into
  `Box<dyn Error>` and propagated with `?` from functions returning a
  `dyn Error`. It has no underlying cause: `source()` returns `None`.
- `From<std::io::Error> for Error<'static>` (`posix` feature only): a
  `std::io::Error` propagated with `?` becomes `Error::UnhandledOwned` with the
  message prefixed by `io error: `.
- `Bytes::into_vec` and `From<Bytes<SIZE>> for Vec<u8>`, copying the buffer
  content up to the first null byte (all `SIZE` bytes when the buffer is full).
  They are the owning counterpart of `Bytes::as_raw_bytes` — note that the
  `to_vec()` reached through `Deref` on `[u8; SIZE]` copies the whole array,
  zero padding included. `bytes.into_vec()` needs no type annotation, while the
  conversion is available as both `Vec::from(bytes)` and
  `let vec: Vec<u8> = bytes.into()`.

### Changed

- POSIX `System::start` installs handlers for `SIGINT` and `SIGTERM` that call
  `System::stop`, so `Ctrl-C` or `kill` make `start()` return instead of
  terminating the process outright, letting the caller shut down gracefully.
  The handler only performs an atomic store and is async-signal-safe.
  `System::stop` is now `#[inline(always)]`.

### Documentation

- The trait-level doc examples are compiled and run as doctests instead of being
  marked `ignore`. They were stale pseudo-code calling APIs that no longer exist
  (`Semaphore::new_with_count`, `Thread::current()`, the four-argument
  `Thread::new`), and several would not have compiled. `--features posix` now
  runs 283 doctests instead of 195.
- `QueueStreamed`'s examples are skipped under the `serde` feature, which
  replaces the `Serialize`/`Deserialize` traits they implement by hand.

### Fixed

- `EventGroupFn::set` is documented as returning the bits *after* the update.
  Both backends return the new value (POSIX reads the mask after the OR,
  FreeRTOS returns `xEventGroupSetBits`'s result); the trait documented the
  value from before the call.

## [1.2.0] - 2026-08-05

Timer ownership and thread joining now behave the same on both backends. See
[Breaking Changes](README.md#breaking-changes) in the README for migration notes.

### Changed

- **BREAKING** — `Timer` clones now share one underlying timer, destroyed exactly
  once when the last handle is dropped. On FreeRTOS a clone previously copied the
  raw handle, so `delete()` through one handle left the others dangling and the
  *first* clone dropped destroyed the timer for everyone; on POSIX the timer and
  its background thread leaked unless `delete()` was called explicitly. Both
  backends now keep the timer in shared state (`TimerShared`), with FreeRTOS timer
  IDs used to reach it from the daemon callback (`vTimerSetTimerID` added to the
  FFI bindings).
- **BREAKING** — a timer callback's return value is handed to the next firing on
  FreeRTOS too; it used to be discarded and the original parameter re-passed.
- **BREAKING** — the handle passed to a timer callback is now non-owning. It
  previously owned the timer and destroyed it on return, so an auto-reload
  FreeRTOS timer deleted itself at its first firing.
- **BREAKING** — `ThreadFn::join` blocks until the thread's closure returns on
  FreeRTOS, matching the trait documentation and the POSIX (`pthread_join`)
  behaviour. It used to call `vTaskDelete` on the target task, killing it
  mid-work — and, since the task wrappers already delete themselves once their
  callback returns, that was a use-after-free for threads that had already
  finished. Every spawned thread now carries an exit latch, so `join` waits for
  the thread and collects its return value on both backends. Code that used
  `join()` to *kill* a FreeRTOS task must call `delete()` instead.

### Fixed

- Null-handle checks added across the FreeRTOS synchronization primitives
  (event group, mutex, queue, semaphore, thread, timer), so operating on a
  deleted or never-created object returns an error instead of dereferencing a
  null handle.
- POSIX `System::elapsed` resolves the lazily-captured start epoch *before*
  sampling the monotonic clock. Sampling first subtracted a later epoch from an
  earlier reading, saturating the first elapsed time to zero.

### Added

- Extensive test coverage on both backends: error/failure paths
  (`std_error_paths_tests.rs`, `error_paths_tests.rs`), system lifecycle,
  trait-level tests, logging, async, timers and utils — roughly 6,000 lines of
  new tests, including deletion-guard failure paths and a test verifying that a
  timer callback dropping the last handle tears the timer down safely.
- `osal-rs-serde` as a dev-dependency of `osal-rs`, so the crate's own tests can
  exercise the `Serialize`/`Deserialize` impls on `Bytes<SIZE>` without changing
  what downstream users link.
- CHANGELOG.md 

## [1.1.0] - 2026-08-02

### Changed

- **BREAKING** — `EventGroupFn::wait` and `wait_with_to_tick` take an explicit
  `wait_for_all_bits: bool`, mirroring FreeRTOS's `xEventGroupWaitBits`:

  ```rust
  let bits = event_group.wait(mask, true, timeout_ticks);   // AND
  let bits = event_group.wait(mask, false, timeout_ticks);  // OR
  ```

  The backends previously disagreed in silence: POSIX only implemented AND-wait,
  while FreeRTOS hardcoded OR-wait (`xWaitForAllBits = pdFALSE`) regardless of
  what the trait documented. Waiting on multiple independent bits could hang
  forever on POSIX while working by accident on FreeRTOS.
- Internal refactor of `MutexFn`/`Mutex` locking and of the `thread_extract_param!`
  macro and `Bytes::fill_str` to `let ... else`; no behaviour change.
- `osal-rs-serde-derive` error reporting consolidated into a single
  `syn::Error::new_spanned(...).to_compile_error()` path (~100 lines removed).

### Fixed

- The POSIX scheduler run loop no longer busy-waits: a delay was added to the
  loop body.

## [1.0.4] - 2026-07-30

### Changed

- `System::get_current_time_us` renamed to `System::get_current_time`, and
  `System::get_ms_from_tick` to `System::get_from_tick`. Deprecated aliases
  (`get_current_time_ms`, `get_ms_from_tick`) are kept for source compatibility
  and marked `#[deprecated(since = "1.0.4")]`.
- `get_from_tick` reimplemented on top of `to_ticks` instead of duplicating the
  conversion.
- `Display` implementations simplified and the `Write` trait impl for `Bytes`
  reworked.
- `osal-rs-serde-derive` moved to `syn` 3 (from 2.0); `quote` and `proc-macro2`
  requirements relaxed to `1`.

### Removed

- Unused `clock_nanosleep` declaration from the POSIX FFI bindings.

### Documentation

- CI test badge (and branch badge) added to the README.

## [1.0.3] - 2026-07-25

### Fixed

- The `posix` feature documentation no longer claims a static library must be
  linked — the POSIX backend links against the system libc only.

### Changed

- The test workflow now declares `pull-requests` permissions, so it can run and
  report on pull requests.

## [1.0.2] - 2026-07-23

### Changed

- `[package.metadata.docs.rs]` added to `osal-rs`, so docs.rs builds the crate
  with `--no-default-features --features posix,async,serde` on
  `x86_64-unknown-linux-gnu` — necessary since 1.0.0 removed the default
  backend, leaving docs.rs with no buildable feature set of its own.

## [1.0.1] - 2026-07-22

### Removed

- The POSIX C porting layer (`osal-rs-porting/posix/`). The POSIX backend now
  binds directly to libc from Rust, so no C sources are compiled and no static
  library is produced for it; the build script and `osal-rs-build` were
  simplified accordingly (the porting layer is still required for FreeRTOS).

### Fixed

- License header placement in the code emitted by `osal-rs-build`.
- POSIX FFI and thread fallout from dropping the C shim.

## [1.0.0] - 2026-07-22

First stable release. The POSIX backend is complete and tested, making it
possible to build, run and test OSAL-RS applications on a host without embedded
hardware.

### Added

- **POSIX backend**, fully implemented on glibc/Linux: threads with a thread
  registry, metadata and state tracking, signal handling and notifications;
  POSIX timers; event groups and semaphores built on `pthread` condition
  variables with `CLOCK_MONOTONIC` support; mutexes with attributes; queues;
  system services. Includes hand-written FFI bindings (~680 lines) and
  build-time type generation.
- **`async` feature** (experimental, backend-agnostic): `async_executor`
  (executor + waker) and `async_primitives` (async `Mutex`, `Queue`,
  `Semaphore`, `WakerSlot`).
- **`real_time` feature**: schedules spawned POSIX threads with `SCHED_FIFO`
  instead of inheriting the creating thread's policy and priority.
- `is_null()` on the synchronization primitives, for checking a handle without
  touching the underlying object.
- `ThreadState` and `ThreadMetadata` in the public trait surface, plus thread
  state tracking.
- FreeRTOS critical-section functions in the porting layer and FFI bindings.
- A host-side test suite (`osal-rs/tests/std_*.rs`) covering threads, timers,
  mutexes, queues, semaphores, event groups, system, utils, duration and async,
  alongside an expanded FreeRTOS suite in `osal-rs-tests`.
- GitHub Actions workflow running the test suite with the POSIX feature.

### Changed

- **BREAKING** — no default backend. `default = ["freertos"]` was removed:
  exactly one of `freertos` / `posix` must be enabled explicitly, or the build
  fails with a `compile_error!`. The features now also forward to
  `osal-rs-build` (`freertos`/`posix`), which is pulled in with
  `default-features = false`.
- **BREAKING** — `System::get_us_from_tick` renamed to `get_ms_from_tick`.
- **BREAKING** — critical-section methods renamed for consistency across the
  trait and both backends.
- **BREAKING** — `Semaphore` is initialized with `UBaseType::MAX` as its count,
  for consistency between backends.
- Thread-related types reorganized; unused definitions dropped.
- POSIX start time initialization moved from `OnceLock` to `pthread_once`.
- `#[inline]` annotations added across hot paths.
- Workspace-internal dependencies bumped to the `1.0` line.

### Removed

- **BREAKING** — `System::get_state` and its tests.
- **BREAKING** — the `alloc` feature dependency; `POSIXAllocator`.
- The `osal_rs_use_sched_fifo` function, replaced by the `real_time` feature
  flag.

### Fixed

- `get_all_thread` no longer double-counts registered threads.
- POSIX monotonic clock and `nanosleep`-based sleeping.
- Waker pointer casting for `Arc<Semaphore>` in the async executor.
- `Bytes` methods made consistent (`from_str` / `from_as_sync_str`).

### Documentation

- Doc examples throughout the crate are now compiled and run as doctests
  (the `ignore` attributes were removed), and examples were added for most
  components.
- README rewritten around backend selection, feature flags and POSIX support.

[Unreleased]: https://github.com/HiHappyGarden/osal-rs/compare/1.5.0...HEAD
[1.5.0]: https://github.com/HiHappyGarden/osal-rs/compare/1.4.0...1.5.0
[1.4.0]: https://github.com/HiHappyGarden/osal-rs/compare/1.3.0...1.4.0
[1.3.0]: https://github.com/HiHappyGarden/osal-rs/compare/1.2.2...1.3.0
[1.2.2]: https://github.com/HiHappyGarden/osal-rs/compare/1.2.1...1.2.2
[1.2.1]: https://github.com/HiHappyGarden/osal-rs/compare/1.2.0...1.2.1
[1.2.0]: https://github.com/HiHappyGarden/osal-rs/compare/1.1.0...1.2.0
[1.1.0]: https://github.com/HiHappyGarden/osal-rs/compare/1.0.4...1.1.0
[1.0.4]: https://github.com/HiHappyGarden/osal-rs/compare/1.0.3...1.0.4
[1.0.3]: https://github.com/HiHappyGarden/osal-rs/compare/1.0.2...1.0.3
[1.0.2]: https://github.com/HiHappyGarden/osal-rs/compare/1.0.1...1.0.2
[1.0.1]: https://github.com/HiHappyGarden/osal-rs/compare/1.0.0...1.0.1
[1.0.0]: https://github.com/HiHappyGarden/osal-rs/compare/0.5.1...1.0.0
