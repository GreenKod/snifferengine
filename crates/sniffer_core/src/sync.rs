//! Poison-tolerant lock helpers.
//!
//! Poisoning means a thread panicked while holding the lock. The data guarded
//! in this engine (maps, pointers, snapshots) is still structurally valid, so
//! recovering the guard keeps the frame loop alive instead of cascading the
//! panic into every other thread.

use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Locks `mutex`, recovering the guard if the previous holder panicked.
pub fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| {
        crate::dev_err!("[sync] recovering poisoned Mutex");
        poisoned.into_inner()
    })
}

/// Reads `lock`, recovering the guard if the previous writer panicked.
pub fn read_or_recover<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| {
        crate::dev_err!("[sync] recovering poisoned RwLock read");
        poisoned.into_inner()
    })
}

/// Writes `lock`, recovering the guard if the previous holder panicked.
pub fn write_or_recover<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|poisoned| {
        crate::dev_err!("[sync] recovering poisoned RwLock write");
        poisoned.into_inner()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn poison_mutex(mutex: &Arc<Mutex<i32>>) {
        let clone = Arc::clone(mutex);
        let _ = std::thread::spawn(move || {
            let _guard = clone.lock().unwrap();
            panic!("poison the mutex");
        })
        .join();
    }

    fn poison_rwlock(lock: &Arc<RwLock<i32>>) {
        let clone = Arc::clone(lock);
        let _ = std::thread::spawn(move || {
            let _guard = clone.write().unwrap();
            panic!("poison the rwlock");
        })
        .join();
    }

    #[test]
    fn recovers_poisoned_mutex() {
        let mutex = Arc::new(Mutex::new(7));
        poison_mutex(&mutex);
        assert!(mutex.lock().is_err(), "the mutex must actually be poisoned");
        assert_eq!(*lock_or_recover(&mutex), 7);
    }

    #[test]
    fn recovers_poisoned_rwlock_read_and_write() {
        let lock = Arc::new(RwLock::new(7));
        poison_rwlock(&lock);
        assert!(lock.read().is_err(), "the rwlock must actually be poisoned");

        assert_eq!(*read_or_recover(&lock), 7);
        *write_or_recover(&lock) = 9;
        assert_eq!(*read_or_recover(&lock), 9);
    }
}
