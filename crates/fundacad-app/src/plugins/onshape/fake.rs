//! A fake Onshape for the tests: each request is answered from a script, and every request is kept.

use std::cell::RefCell;
use std::collections::VecDeque;

use super::client::{Transport, WebRequest, WebResponse};

#[derive(Default)]
pub struct Fake {
    pub replies: RefCell<VecDeque<Result<WebResponse, String>>>,
    pub sent: RefCell<Vec<WebRequest>>,
}

impl Fake {
    pub fn new(replies: Vec<Result<WebResponse, String>>) -> Fake {
        Fake { replies: RefCell::new(replies.into()), sent: RefCell::default() }
    }

    pub fn urls(&self) -> Vec<String> {
        self.sent.borrow().iter().map(|r| format!("{} {}", r.method, r.url)).collect()
    }
}

impl Transport for Fake {
    fn send(&self, req: &WebRequest) -> Result<WebResponse, String> {
        self.sent.borrow_mut().push(req.clone());
        self.replies.borrow_mut().pop_front().unwrap_or_else(|| Err(format!("no reply scripted for {}", req.url)))
    }
}

pub fn json(status: u16, text: &str) -> Result<WebResponse, String> {
    Ok(WebResponse { status, text: Some(text.into()), ..Default::default() })
}

pub fn redirect(status: u16, to: &str) -> Result<WebResponse, String> {
    Ok(WebResponse { status, location: Some(to.into()), ..Default::default() })
}
