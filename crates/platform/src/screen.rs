//! Raised by macOS when the screen locks, so the session locks with it.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Watches until dropped; dropping removes the observer, so a remounted
/// screen does not pile observers up in the notification center.
pub struct ScreenWatch {
    locked: Arc<AtomicBool>,
    #[cfg(target_os = "macos")]
    observer:
        objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>,
}

impl ScreenWatch {
    pub fn start() -> Self {
        let locked = Arc::new(AtomicBool::new(false));
        #[cfg(target_os = "macos")]
        {
            use block2::RcBlock;
            use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};
            use std::ptr::NonNull;

            let flag = locked.clone();
            let block = RcBlock::new(move |_: NonNull<NSNotification>| {
                flag.store(true, Ordering::SeqCst);
            });
            let observer = unsafe {
                NSDistributedNotificationCenter::defaultCenter()
                    .addObserverForName_object_queue_usingBlock(
                        Some(&NSString::from_str("com.apple.screenIsLocked")),
                        None,
                        None,
                        &block,
                    )
            };
            Self { locked, observer }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self { locked }
        }
    }

    /// True once after each screen lock.
    pub fn take(&self) -> bool {
        self.locked.swap(false, Ordering::SeqCst)
    }
}

#[cfg(target_os = "macos")]
impl Drop for ScreenWatch {
    fn drop(&mut self) {
        use objc2::runtime::AnyObject;
        use objc2_foundation::NSDistributedNotificationCenter;
        // The token returned by `addObserverForName…` is what gets removed.
        let observer: &AnyObject = (*self.observer).as_ref();
        unsafe { NSDistributedNotificationCenter::defaultCenter().removeObserver(observer) };
    }
}
