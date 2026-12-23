//! Per-id ordered writes: one in flight per id; chunks that come meanwhile join into the next
//! write. No timers.

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::App;
use kira_backend::CallError;

type SendFn = Rc<dyn Fn(&str, Vec<u8>) -> Pin<Box<dyn Future<Output = Result<(), CallError>>>>>;
type OnError = Rc<dyn Fn(&str, CallError)>;

struct Lane {
    /// Tells a lane that was dropped and made again from the one an old write belongs to.
    generation: u64,
    queued: Vec<Vec<u8>>,
}

#[derive(Default)]
struct Lanes {
    by_id: HashMap<String, Lane>,
    next_generation: u64,
}

pub struct OrderedWrites {
    send: SendFn,
    on_error: OnError,
    lanes: Rc<RefCell<Lanes>>,
}

impl OrderedWrites {
    pub fn new(
        send: impl Fn(&str, Vec<u8>) -> Pin<Box<dyn Future<Output = Result<(), CallError>>>> + 'static,
        on_error: impl Fn(&str, CallError) + 'static,
    ) -> Self {
        Self {
            send: Rc::new(send),
            on_error: Rc::new(on_error),
            lanes: Rc::default(),
        }
    }

    pub fn write(&self, id: &str, bytes: Vec<u8>, cx: &App) {
        let generation = {
            let mut lanes = self.lanes.borrow_mut();
            if let Some(lane) = lanes.by_id.get_mut(id) {
                lane.queued.push(bytes);
                return;
            }
            lanes.next_generation += 1;
            let generation = lanes.next_generation;
            lanes.by_id.insert(
                id.to_owned(),
                Lane {
                    generation,
                    queued: Vec::new(),
                },
            );
            generation
        };
        let (send, on_error, lanes, id) = (
            self.send.clone(),
            self.on_error.clone(),
            self.lanes.clone(),
            id.to_owned(),
        );
        cx.spawn(async move |_| {
            let mut chunk = bytes;
            loop {
                if let Err(error) = send(&id, chunk).await {
                    on_error(&id, error);
                }
                let mut lanes = lanes.borrow_mut();
                match lanes.by_id.get_mut(&id) {
                    Some(lane) if lane.generation == generation => {
                        if lane.queued.is_empty() {
                            lanes.by_id.remove(&id);
                            return;
                        }
                        chunk = lane.queued.drain(..).flatten().collect();
                    }
                    _ => return,
                }
            }
        })
        .detach();
    }

    /// Forgets `id`: chunks that wait are discarded; a write in flight ends unobserved.
    pub fn drop_lane(&self, id: &str) {
        self.lanes.borrow_mut().by_id.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::TestAppContext;

    use super::OrderedWrites;

    type Log = Rc<RefCell<Vec<(String, Vec<u8>)>>>;

    fn writes(cx: &TestAppContext) -> (OrderedWrites, Log) {
        let executor = cx.executor();
        let log = Log::default();
        let seen = log.clone();
        let writes = OrderedWrites::new(
            move |id, bytes| {
                seen.borrow_mut().push((id.to_owned(), bytes));
                let executor = executor.clone();
                Box::pin(async move {
                    executor.timer(Duration::from_millis(10)).await;
                    Ok(())
                })
            },
            |_, _| {},
        );
        (writes, log)
    }

    fn write_all(writes: &OrderedWrites, chunks: &[(&str, &[u8])], cx: &mut TestAppContext) {
        cx.update(|cx| {
            for (id, bytes) in chunks {
                writes.write(id, bytes.to_vec(), cx);
            }
        });
    }

    #[gpui::test]
    fn chunks_typed_meanwhile_join_into_the_next_write(cx: &mut TestAppContext) {
        let (writes, log) = writes(cx);
        write_all(
            &writes,
            &[("a", b"1"), ("a", b"2"), ("a", b"3"), ("b", b"x")],
            cx,
        );
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
        let log = log.borrow();
        let of = |id: &str| -> Vec<Vec<u8>> {
            log.iter()
                .filter(|(i, _)| i == id)
                .map(|(_, b)| b.clone())
                .collect()
        };
        assert_eq!(of("a"), [b"1".to_vec(), b"23".to_vec()]);
        assert_eq!(of("b"), [b"x".to_vec()]);
    }

    #[gpui::test]
    fn a_dropped_lane_discards_what_waits(cx: &mut TestAppContext) {
        let (writes, log) = writes(cx);
        write_all(&writes, &[("a", b"1"), ("a", b"2")], cx);
        writes.drop_lane("a");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        assert_eq!(log.borrow().len(), 1);
    }
}
