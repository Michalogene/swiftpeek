//! Iterative release of nested values.
//!
//! Dropping a value releases its elements; a linked list of a million enum nodes (or nested
//! arrays, or a chain of closures) would recurse a million times and overflow the stack. Every
//! container hands its elements to [`release`], which queues them on a thread-local stack and
//! drops them one at a time: the drop depth stays constant whatever the shape of the data.

use std::cell::{Cell, RefCell};

use crate::value::Value;

thread_local! {
    static QUEUE: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
    static DRAINING: Cell<bool> = const { Cell::new(false) };
}

/// Releases `values` without recursing.
pub(crate) fn release(mut values: Vec<Value>) {
    // Scalars and strings cannot nest: drop them right away.
    values.retain(Value::is_container);
    if values.is_empty() {
        return;
    }
    let Ok(was_draining) = DRAINING.try_with(|d| d.replace(true)) else {
        // Thread-local storage is being destroyed: drop normally.
        drop(values);
        return;
    };
    let leftover = QUEUE
        .try_with(|q| match q.try_borrow_mut() {
            Ok(mut q) => {
                q.append(&mut values);
                None
            }
            Err(_) => Some(std::mem::take(&mut values)),
        })
        .ok()
        .flatten();
    drop(leftover);
    if was_draining {
        return;
    }
    loop {
        let next = QUEUE
            .try_with(|q| q.try_borrow_mut().ok().and_then(|mut q| q.pop()))
            .ok()
            .flatten();
        match next {
            // Dropping `v` may call `release` again: it only pushes, we keep draining here.
            Some(v) => drop(v),
            None => break,
        }
    }
    let _ = DRAINING.try_with(|d| d.set(false));
}
