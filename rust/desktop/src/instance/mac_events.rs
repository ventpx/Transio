//! Launch Services delivers URLs as GetURL Apple Events to an already running application.
use async_channel::Sender;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSObject, NSObjectProtocol};

const GET_URL: u32 = u32::from_be_bytes(*b"GURL");
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

define_class!(
    // SAFETY: NSObject imposes no subclassing requirements. Apple Events run on the main thread.
    #[unsafe(super = NSObject)]
    #[name = "EasydictRustURLHandler"]
    #[thread_kind = MainThreadOnly]
    #[ivars = Sender<Option<String>>]
    struct Handler;

    unsafe impl NSObjectProtocol for Handler {}
    impl Handler {
        #[unsafe(method(receiveURL:reply:))]
        fn receive(&self, event: &NSAppleEventDescriptor, _reply: Option<&NSAppleEventDescriptor>) {
            if let Some(url) = event.paramDescriptorForKeyword(DIRECT_OBJECT).and_then(|v| v.stringValue()) {
                let url = url.to_string();
                if easydict_platform::query_from_url(&url).is_ok() {
                    let _ = self.ivars().try_send(Some(url));
                }
            }
        }
    }
);

pub(super) struct Registration {
    _handler: Retained<Handler>,
}

impl Registration {
    pub(super) fn install(sender: Sender<Option<String>>) -> std::io::Result<Self> {
        let mtm = MainThreadMarker::new()
            .ok_or_else(|| std::io::Error::other("URL handler needs the main thread."))?;
        let allocated = Handler::alloc(mtm).set_ivars(sender);
        // SAFETY: Initialize the allocated NSObject after setting its Rust ivars. The selector
        // above accepts the two Apple Event descriptors required by NSAppleEventManager.
        let handler: Retained<Handler> = unsafe { msg_send![super(allocated), init] };
        unsafe {
            NSAppleEventManager::sharedAppleEventManager()
                .setEventHandler_andSelector_forEventClass_andEventID(
                    &handler,
                    sel!(receiveURL:reply:),
                    GET_URL,
                    GET_URL,
                );
        }
        Ok(Self { _handler: handler })
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        NSAppleEventManager::sharedAppleEventManager()
            .removeEventHandlerForEventClass_andEventID(GET_URL, GET_URL);
    }
}
