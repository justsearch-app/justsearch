//! Work beside the desk that ends with one answer to the page: a thread of its own, and one at a
//! time of its kind. The next may be asked for as soon as the answer is there.
use crate::{desk::post, identity::Result};
use jsr_sys::window::Port;
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

#[derive(Default)]
pub struct Errand(Arc<AtomicBool>);

impl Errand {
    /// The answer to `id` holds what `work` gives, or why not under "error". `busy`: what is said
    /// while one like it is still going.
    pub fn run(
        &self,
        port: &Port,
        (kind, id): (&'static str, u32),
        busy: &str,
        work: impl FnOnce() -> Result<Value> + Send + 'static,
    ) {
        let port = port.clone();
        self.go(move |data| post(&port, data), (kind, id), busy, work);
    }

    fn go(
        &self,
        tell: impl Fn(Value) + Clone + Send + 'static,
        (kind, id): (&'static str, u32),
        busy: &str,
        work: impl FnOnce() -> Result<Value> + Send + 'static,
    ) {
        let answer = move |result: Result<Value>| {
            let mut data = result.unwrap_or_else(|error| json!({"error":error}));
            data["kind"] = json!(kind);
            data["id"] = json!(id);
            data
        };
        if self.0.swap(true, Ordering::AcqRel) && !jsr_engine::plant("desktop-errands-side-by-side")
        {
            return tell(answer(Err(busy.into())));
        }
        let (going, out) = (self.0.clone(), tell.clone());
        let started = thread::Builder::new()
            .name(format!("letter-{kind}"))
            .spawn(move || {
                let data = answer(work());
                going.store(false, Ordering::Release);
                out(data);
            });
        if let Err(e) = started {
            self.0.store(false, Ordering::Release);
            tell(answer(Err(format!("This couldn’t be started: {e}"))));
        }
    }
}

#[cfg(test)]
#[test]
fn a_second_errand_is_refused_while_the_first_goes_on_and_taken_once_it_has_answered() {
    let (tell, told) = std::sync::mpsc::channel();
    let (end, until) = std::sync::mpsc::channel::<()>();
    let errand = Errand::default();
    let go = |id, work: Box<dyn FnOnce() -> Result<Value> + Send>| {
        let tell = tell.clone();
        errand.go(
            move |data| tell.send(data).unwrap(),
            ("list", id),
            "Still busy.",
            work,
        )
    };
    let next = || {
        told.recv_timeout(std::time::Duration::from_secs(20))
            .unwrap()
    };
    go(
        1,
        Box::new(move || {
            until.recv().unwrap();
            Ok(json!({"rows":2}))
        }),
    );
    go(2, Box::new(|| Ok(json!({}))));
    assert_eq!(next(), json!({"kind":"list","id":2,"error":"Still busy."}));
    end.send(()).unwrap();
    assert_eq!(next(), json!({"kind":"list","id":1,"rows":2}));
    go(3, Box::new(|| Err("Not there.".into())));
    assert_eq!(next(), json!({"kind":"list","id":3,"error":"Not there."}));
}
