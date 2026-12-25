#![deny(unsafe_code)]
use std::{
    collections::{BTreeMap, VecDeque},
    time::Duration,
};
pub const SOFT: usize = 8 * 1024 * 1024;
pub const MAX: usize = 64 * 1024 * 1024;
pub const FRAMES: usize = 4096;
pub const POLL: Duration = Duration::from_millis(25);
#[derive(Debug, PartialEq, Eq)]
pub struct Overflow {
    pub frames: usize,
    pub bytes: usize,
}
struct Frame<L> {
    id: u64,
    bytes: Vec<u8>,
    _lease: L,
}
/// A sender's next finish time includes the size of its first parked frame.
struct Sender<L> {
    sent: u128,
    queue: VecDeque<Frame<L>>,
}
pub struct Queue<L> {
    high: VecDeque<Frame<L>>,
    normal: BTreeMap<u64, Sender<L>>,
    bytes: usize,
    count: usize,
    next: u64,
    clock: u128,
    budget: usize,
}
impl<L> Default for Queue<L> {
    fn default() -> Self {
        Self::new(MAX)
    }
}
impl<L> Queue<L> {
    pub fn new(budget: usize) -> Self {
        Self {
            high: VecDeque::new(),
            normal: BTreeMap::new(),
            bytes: 0,
            count: 0,
            next: 0,
            clock: 0,
            budget: budget.min(MAX),
        }
    }
    fn overflow(&mut self) -> Overflow {
        let evidence = Overflow {
            frames: self.count,
            bytes: self.bytes,
        };
        self.high.clear();
        self.normal.clear();
        self.bytes = 0;
        self.count = 0;
        evidence
    }
    pub fn park(
        &mut self,
        sender: u64,
        high: bool,
        bytes: Vec<u8>,
        lease: L,
    ) -> Result<u64, Overflow> {
        if bytes.len() > SOFT || bytes.len() > self.budget - self.bytes || self.count == FRAMES {
            return Err(self.overflow());
        }
        self.next += 1;
        self.bytes += bytes.len();
        self.count += 1;
        let frame = Frame {
            id: self.next,
            bytes,
            _lease: lease,
        };
        if high {
            self.high.push_back(frame)
        } else {
            self.normal
                .entry(sender)
                .or_insert_with(|| Sender {
                    sent: self.clock,
                    queue: VecDeque::new(),
                })
                .queue
                .push_back(frame)
        }
        Ok(self.next)
    }
    pub fn cancel(&mut self, id: u64) -> bool {
        let mut removed = None;
        for q in
            std::iter::once(&mut self.high).chain(self.normal.values_mut().map(|s| &mut s.queue))
        {
            if let Some(i) = q.iter().position(|f| f.id == id) {
                removed = q.remove(i);
                break;
            }
        }
        self.normal.retain(|_, s| !s.queue.is_empty());
        if let Some(frame) = removed {
            self.count -= 1;
            self.bytes -= frame.bytes.len();
            true
        } else {
            false
        }
    }
    /// Call immediately after parking or on each drain poll. Err is the overflow event.
    pub fn drain(
        &mut self,
        mut buffered: usize,
        mut send: impl FnMut(&[u8]) -> bool,
    ) -> Result<(), Overflow> {
        while self.count > 0 && buffered < SOFT {
            let key = self.high.is_empty().then(|| {
                *self
                    .normal
                    .iter()
                    .min_by_key(|(_, s)| (s.sent + s.queue[0].bytes.len() as u128, s.queue[0].id))
                    .unwrap()
                    .0
            });
            let frame = match key {
                None => &self.high[0],
                Some(k) => &self.normal[&k].queue[0],
            };
            let n = frame.bytes.len();
            if buffered + n > SOFT {
                break;
            }
            if !send(&frame.bytes) {
                return Err(self.overflow());
            }
            buffered += n;
            self.bytes -= n;
            self.count -= 1;
            if let Some(k) = key {
                let s = self.normal.get_mut(&k).unwrap();
                s.sent += n as u128;
                self.clock = self.clock.max(s.sent);
                s.queue.pop_front();
                if s.queue.is_empty() {
                    self.normal.remove(&k);
                }
            } else {
                self.high.pop_front();
            }
        }
        Ok(())
    }
}
#[test]
fn lanes() {
    let mut q = Queue::new(32);
    q.park(1, false, vec![1; 5], ()).unwrap();
    q.park(2, false, vec![2], ()).unwrap();
    q.park(1, true, vec![3], ()).unwrap();
    let id = q.park(2, true, vec![4], ()).unwrap();
    assert!(q.cancel(id));
    let mut order = vec![];
    q.drain(0, |f| {
        order.push(f[0]);
        true
    })
    .unwrap();
    assert_eq!(order, [3, 2, 1]);
    q.park(1, true, vec![0; 30], ()).unwrap();
    assert_eq!(
        q.park(1, true, vec![0; 3], ()),
        Err(Overflow {
            frames: 1,
            bytes: 30
        })
    );
    assert_eq!(q.count, 0)
}
