//! Internal pages: `https://lutra.localhost/…` (shown as `lutra://…`) answered from the app,
//! the same files wry served to WebView2 (`pages::serve`).
use cef::*;
use std::sync::{Arc, Mutex};

pub(super) fn register() {
    for host in ["lutra.localhost", "lepton.localhost", "axnox.localhost"] {
        let mut f = Factory::new();
        register_scheme_handler_factory(Some(&CefString::from("https")), Some(&CefString::from(host)), Some(&mut f));
    }
}

wrap_scheme_handler_factory! {
    struct Factory;

    impl SchemeHandlerFactory {
        fn create(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _scheme_name: Option<&CefString>, request: Option<&mut Request>) -> Option<ResourceHandler> {
            let url = request.map(|r| CefString::from(&r.url()).to_string()).unwrap_or_default();
            let req = http::Request::builder().uri(url.as_str()).body(Vec::new()).ok()?;
            let res = crate::pages::serve(req);
            let mime = res.headers().get(http::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("text/html").to_string();
            let (mime, charset) = match mime.split_once(';') {
                Some((m, rest)) => (m.trim().to_string(), rest.trim().strip_prefix("charset=").unwrap_or("").to_string()),
                None => (mime, String::new()),
            };
            Some(Answer::new(res.status().as_u16() as i32, mime, charset, Arc::new(Mutex::new((res.into_body().into_owned(), 0)))))
        }
    }
}

wrap_resource_handler! {
    struct Answer {
        status: i32,
        mime: String,
        charset: String,
        body: Arc<Mutex<(Vec<u8>, usize)>>,
    }

    impl ResourceHandler {
        fn open(&self, _request: Option<&mut Request>, handle_request: Option<&mut i32>, _callback: Option<&mut Callback>) -> i32 {
            if let Some(h) = handle_request {
                *h = 1;
            }
            1
        }

        fn response_headers(&self, response: Option<&mut Response>, response_length: Option<&mut i64>, _redirect_url: Option<&mut CefString>) {
            if let Some(r) = response {
                r.set_status(self.status);
                r.set_mime_type(Some(&CefString::from(self.mime.as_str())));
                if !self.charset.is_empty() {
                    r.set_charset(Some(&CefString::from(self.charset.as_str())));
                }
                // the pages are part of the app: never from a stale cache
                r.set_header_by_name(Some(&CefString::from("Cache-Control")), Some(&CefString::from("no-store")), 1);
            }
            if let Some(n) = response_length {
                *n = self.body.lock().unwrap().0.len() as i64;
            }
        }

        fn read(&self, data_out: *mut u8, bytes_to_read: i32, bytes_read: Option<&mut i32>, _callback: Option<&mut ResourceReadCallback>) -> i32 {
            let mut b = self.body.lock().unwrap();
            let (data, pos) = &mut *b;
            let n = (data.len() - *pos).min(bytes_to_read.max(0) as usize);
            if n > 0 {
                unsafe { std::ptr::copy_nonoverlapping(data.as_ptr().add(*pos), data_out, n) };
                *pos += n;
            }
            if let Some(r) = bytes_read {
                *r = n as i32;
            }
            (n > 0) as i32
        }
    }
}
