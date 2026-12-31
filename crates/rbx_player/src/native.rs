//! The phone's own side of an app: the store and the ads only speak Java or
//! Swift. A few lines of those (`android/` and `ios/` beside `src/`) answer
//! here in JSON texts, one way for both phones: [`Native::ask`] never waits,
//! [`Native::next`] gives one thing they had to say.
//!
//! What goes over it is in [`crate::shop::bridge`] and [`crate::ads`].

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::Value;

use crate::shop::products::Side;

/// The phone's side, as the host has it.
#[derive(Debug, Clone, Copy)]
pub struct Native {
    pub side: Side,
    pub ask: fn(&str),
    pub next: fn() -> Option<String>,
    /// What this build has in it.
    pub shop: bool,
    pub ads: bool,
}

/// The line to it, which the shop and the ads share.
#[derive(Debug)]
pub struct Line {
    pub native: Native,
    shop: Vec<Value>,
    ads: Vec<Value>,
}

pub type Shared = Rc<RefCell<Line>>;

impl Line {
    pub fn open(native: Native) -> Shared {
        Rc::new(RefCell::new(Line {
            native,
            shop: Vec::new(),
            ads: Vec::new(),
        }))
    }

    pub fn ask(&self, what: &Value) {
        (self.native.ask)(&what.to_string());
    }

    fn pull(&mut self) {
        while let Some(said) = (self.native.next)() {
            let Ok(said) = serde_json::from_str::<Value>(&said) else {
                continue;
            };
            match said["to"].as_str() {
                Some("shop") => self.shop.push(said),
                Some("ads") => self.ads.push(said),
                _ => {}
            }
        }
    }

    /// What the store said since the last call.
    pub fn shop(&mut self) -> Vec<Value> {
        self.pull();
        std::mem::take(&mut self.shop)
    }

    /// What the ads said since the last call.
    pub fn ads(&mut self) -> Vec<Value> {
        self.pull();
        std::mem::take(&mut self.ads)
    }
}
