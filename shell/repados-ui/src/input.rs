#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Action {
    Next,
    Previous,
    Home,
    Down(i32, i32),
    Up(i32, i32),
    Cancel,
    ReturnHome,
}
pub fn key(code: u16, value: i32) -> Option<Action> {
    if value != 1 {
        return None;
    }
    match code {
        114 => Some(Action::Previous),
        115 => Some(Action::Next),
        172 | 102 => Some(Action::Home),
        _ => None,
    }
}

#[derive(Default, Clone, Copy)]
struct Slot {
    active: bool,
    x: Option<i32>,
    y: Option<i32>,
}
pub struct Touch {
    slots: [Slot; 32],
    slot: usize,
    axes: [(i32, i32); 2],
    start: Option<(usize, i32, i32)>,
    pair: Option<[(usize, i32, i32); 2]>,
    suppress: bool,
    dragged: bool,
    multi: bool,
    contacts: usize,
}
impl Touch {
    pub fn new(axes: [(i32, i32); 2]) -> Self {
        Self {
            axes,
            slots: [Slot::default(); 32],
            slot: 0,
            start: None,
            pair: None,
            suppress: false,
            dragged: false,
            multi: false,
            contacts: 0,
        }
    }
    fn scale(&self, i: usize, v: i32) -> Option<i32> {
        let (lo, hi) = self.axes[i];
        if hi <= lo || !(lo..=hi).contains(&v) {
            return None;
        }
        Some(
            ((i64::from(v) - i64::from(lo)) * [1535, 2047][i] / (i64::from(hi) - i64::from(lo)))
                as i32,
        )
    }
    fn point(&self, id: usize) -> Option<(usize, i32, i32)> {
        let s = self.slots[id];
        Some((id, s.x?, s.y?))
    }
    fn reset(&mut self) {
        self.start = None;
        self.pair = None;
        self.multi = false;
        self.dragged = false;
        self.contacts = 0;
        self.suppress = false;
    }
    fn cancel(&mut self) -> Option<Action> {
        self.suppress = true;
        self.pair = None;
        self.start.take().map(|_| Action::Cancel)
    }
    // Never replay gestures from before an overrun. Require all fingers up first.
    fn resync(&mut self, slot: usize, records: &[(i32, i32, i32)]) {
        *self = Self::new(self.axes);
        self.slot = slot;
        for (i, &(id, x, y)) in records.iter().enumerate() {
            self.slots[i] = Slot {
                active: id >= 0,
                x: self.scale(0, x),
                y: self.scale(1, y),
            };
            self.suppress |= id >= 0;
        }
    }
    pub fn feed(&mut self, kind: u16, code: u16, value: i32) -> Option<Action> {
        if kind == 3 {
            match code {
                47 => {
                    if (0..32).contains(&value) {
                        self.slot = value as usize
                    } else {
                        return self.cancel();
                    }
                }
                57 => {
                    let s = &mut self.slots[self.slot];
                    let was = s.active;
                    s.active = value >= 0;
                    if value >= 0 {
                        self.contacts += 1
                    }
                    if was == s.active || value < -1 || self.contacts > 2 {
                        return self.cancel();
                    }
                }
                53 | 54 => {
                    let i = usize::from(code - 53);
                    let pos = self.scale(i, value);
                    let s = &mut self.slots[self.slot];
                    if i == 0 {
                        s.x = pos
                    } else {
                        s.y = pos
                    }
                    if pos.is_none() {
                        return self.cancel();
                    }
                }
                _ => {}
            }
        }
        if kind != 0 || code != 0 {
            return None;
        }
        let mut active = self
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.active)
            .map(|(i, _)| i);
        let (first, second, third) = (active.next(), active.next(), active.next());
        if self.suppress {
            if first.is_none() {
                self.reset()
            }
            return None;
        }
        if third.is_some() {
            return self.cancel();
        }
        if let (Some(a), Some(b)) = (first, second) {
            if !self.multi {
                self.multi = true;
                self.pair = self.point(a).zip(self.point(b)).map(|(x, y)| [x, y]);
                self.start = None;
                return Some(Action::Cancel);
            }
            return None;
        }
        if self.multi {
            if first.is_some() {
                return None;
            }
            let home = self.pair.is_some_and(|pair| {
                pair.iter().all(|&(i, x, y)| {
                    self.point(i)
                        .is_some_and(|(_, xx, yy)| y - yy >= 180 && (xx - x).abs() <= 100)
                })
            });
            self.reset();
            return home.then_some(Action::ReturnHome);
        }
        if self.contacts > 1 {
            let result = self.cancel();
            if first.is_none() {
                self.reset()
            }
            return result;
        }
        if let Some((id, x, y)) = self.start {
            let (_, xx, yy) = self.point(id)?;
            let (dx, dy) = (xx - x, yy - y);
            if first.is_none() {
                let tap = !self.dragged && dx.abs() <= 45 && dy.abs() <= 45;
                self.reset();
                if tap {
                    return Some(Action::Up(xx, yy));
                }
                if dx.abs() >= 180 && dx.abs() >= 2 * dy.abs() {
                    return Some(if dx < 0 {
                        Action::Next
                    } else {
                        Action::Previous
                    });
                }
                return Some(Action::Cancel);
            }
            if !self.dragged && (dx.abs() > 45 || dy.abs() > 45) {
                self.dragged = true;
                return Some(Action::Cancel);
            }
        } else if let Some(i) = first {
            let p = self.point(i)?;
            self.start = Some(p);
            return Some(Action::Down(p.1, p.2));
        } else {
            self.reset()
        }
        None
    }
}
#[derive(Default)]
struct Stream {
    dropped: bool,
}
#[derive(PartialEq, Debug)]
enum Step {
    Cancel,
    Skip,
    Sync,
    Process,
}
impl Stream {
    fn accept(&mut self, k: u16, c: u16) -> Step {
        if k == 0 && c == 3 {
            self.dropped = true;
            return Step::Cancel;
        }
        if !self.dropped {
            return Step::Process;
        }
        if k == 0 && c == 0 {
            self.dropped = false;
            return Step::Sync;
        }
        Step::Skip
    }
}
#[cfg(target_os = "linux")]
pub mod linux {
    use super::*;
    use std::{
        fs::{File, OpenOptions},
        io::{self, Read},
        os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    };
    pub struct Input {
        file: File,
        stream: Stream,
        touch: Option<Touch>,
    }
    fn axis(f: &File, id: u32) -> io::Result<[i32; 6]> {
        let mut a = [0i32; 6];
        // EVIOCGABS copies a 24-byte input_absinfo into this writable array.
        if unsafe { libc::ioctl(f.as_raw_fd(), (0x80184540u32 + id) as _, a.as_mut_ptr()) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(a)
    }
    fn snapshot(file: &File, t: &mut Touch) -> io::Result<()> {
        // EVIOCGMTSLOTS: code followed by up to 32 signed slot values.
        let read = |code: i32| -> io::Result<[i32; 33]> {
            let mut vals = [-1i32; 33];
            vals[0] = code;
            // SAFETY: _IOC size is exactly 132 bytes. The buffer is alive and writable.
            if unsafe { libc::ioctl(file.as_raw_fd(), 0x8084450au32 as _, vals.as_mut_ptr()) } < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(vals)
        };
        let ids = read(57)?;
        let x = read(53)?;
        let y = read(54)?;
        let slot = axis(file, 47)?;
        if !(0..32).contains(&slot[2]) || !(0..=slot[2]).contains(&slot[0]) {
            return Err(io::Error::other("invalid slot range"));
        }
        let count = slot[2] as usize + 1;
        let mut records = [(-1, 0, 0); 32];
        for i in 0..count {
            records[i] = (ids[i + 1], x[i + 1], y[i + 1])
        }
        t.resync(slot[0] as usize, &records[..count]);
        Ok(())
    }
    impl Input {
        pub fn has_touch(&self) -> bool {
            self.touch.is_some()
        }
    }
    pub fn discover() -> io::Result<Vec<Input>> {
        let mut inputs = vec![];
        for entry in std::fs::read_dir("/sys/class/input")? {
            let entry = entry?;
            let id = entry.file_name();
            let id = id.to_string_lossy();
            if !id.starts_with("event") {
                continue;
            }
            let path = entry.path().join("device");
            let name = std::fs::read_to_string(path.join("name"))?;
            let axes = std::fs::read_to_string(path.join("capabilities/abs"))?;
            let bits =
                u64::from_str_radix(axes.split_whitespace().last().unwrap_or("0"), 16).unwrap_or(0);
            let mt = [47, 53, 54, 57].iter().all(|i| bits & (1u64 << i) != 0);
            if !mt && name.trim() != "gpio-keys" {
                continue;
            }
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(format!("/dev/input/{id}"))?;
            let touch = if mt {
                let a = axis(&file, 53)?;
                let b = axis(&file, 54)?;
                let slot = axis(&file, 47)?;
                if a[2] <= a[1]
                    || b[2] <= b[1]
                    || slot[1] != 0
                    || slot[2] >= 32
                    || !(0..=slot[2]).contains(&slot[0])
                {
                    continue;
                }
                let mut t = Touch::new([(a[1], a[2]), (b[1], b[2])]);
                snapshot(&file, &mut t)?;
                Some(t)
            } else {
                None
            };
            eprintln!("{id} {} mt={mt}", name.trim());
            inputs.push(Input {
                file,
                touch,
                stream: Stream::default(),
            });
        }
        if inputs.is_empty() {
            return Err(io::Error::other("no suitable input device"));
        }
        Ok(inputs)
    }
    pub fn poll(inputs: &mut [Input], ms: i32) -> io::Result<Vec<Action>> {
        let mut fds: Vec<_> = inputs
            .iter()
            .map(|d| libc::pollfd {
                fd: d.file.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        // poll borrows the array for the duration of this call only.
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, ms) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut out = vec![];
        for (d, f) in inputs.iter_mut().zip(fds) {
            if f.revents == 0 {
                continue;
            }
            if f.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
                return Err(io::Error::other("input disconnected"));
            }
            let mut buf = [0u8; 24 * 64];
            let n = match d.file.read(&mut buf) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                other => other?,
            };
            if n == 0 || n % 24 != 0 {
                return Err(io::Error::other("bad ARM64 input_event"));
            }
            for e in buf[..n].as_chunks::<24>().0 {
                let k = u16::from_ne_bytes([e[16], e[17]]);
                let c = u16::from_ne_bytes([e[18], e[19]]);
                let v = i32::from_ne_bytes(e[20..].try_into().unwrap());
                match d.stream.accept(k, c) {
                    Step::Cancel => {
                        out.clear();
                        out.push(Action::Cancel);
                        continue;
                    }
                    Step::Skip => continue,
                    Step::Sync => {
                        if let Some(t) = &mut d.touch {
                            snapshot(&d.file, t)?;
                            break;
                        }
                        continue;
                    }
                    Step::Process => {}
                }
                if let Some(t) = &mut d.touch {
                    out.extend(t.feed(k, c, v))
                } else if k == 1 {
                    out.extend(key(c, v))
                }
            }
        }
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gesture() {
        let mut t = Touch::new([(10, 3080), (0, 4094)]);
        let sync = |t: &mut Touch| t.feed(0, 0, 0);
        t.feed(3, 57, 1);
        t.feed(3, 53, 2608);
        t.feed(3, 54, 3036);
        assert_eq!(sync(&mut t), Some(Action::Down(1299, 1518)));
        t.feed(3, 57, -1);
        assert_eq!(sync(&mut t), Some(Action::Up(1299, 1518)));
        t.feed(3, 57, 2);
        sync(&mut t);
        t.feed(3, 47, 1);
        t.feed(3, 57, 3);
        assert_eq!(sync(&mut t), Some(Action::Cancel));
        assert_eq!(key(116, 1), None);
        assert_eq!(key(172, 2), None);
    }
}
#[cfg(test)]
mod gestures {
    use super::*;
    fn touch() -> Touch {
        Touch::new([(0, 1535), (0, 2047)])
    }
    fn pos(t: &mut Touch, id: i32, x: i32, y: i32) {
        t.feed(3, 47, id);
        t.feed(3, 53, x);
        t.feed(3, 54, y);
    }
    fn track(t: &mut Touch, id: i32, v: i32) {
        t.feed(3, 47, id);
        t.feed(3, 57, v);
    }
    fn sync(t: &mut Touch) -> Option<Action> {
        t.feed(0, 0, 0)
    }
    #[test]
    fn swipes_and_drag_cancellation() {
        for (x, y, want) in [
            (200, 490, Action::Next),
            (820, 530, Action::Previous),
            (710, 900, Action::Cancel),
            (555, 500, Action::Cancel),
        ] {
            let mut t = touch();
            track(&mut t, 0, 7);
            pos(&mut t, 0, 500, 500);
            sync(&mut t);
            pos(&mut t, 0, x, y);
            assert_eq!(sync(&mut t), Some(Action::Cancel));
            track(&mut t, 0, -1);
            assert_eq!(sync(&mut t), Some(want));
        }
    }
    #[test]
    fn two_up_never_taps() {
        for (y, want) in [(400, Some(Action::ReturnHome)), (690, None)] {
            let mut t = touch();
            for i in [0, 1] {
                track(&mut t, i, i);
                pos(&mut t, i, 500 + i * 300, 700);
                sync(&mut t);
            }
            for i in [0, 1] {
                pos(&mut t, i, 500 + i * 300, y);
                track(&mut t, i, -1);
            }
            assert_eq!(sync(&mut t), want);
        }
    }
    #[test]
    fn five_contacts_then_clean_tap() {
        let mut t = touch();
        for i in 0..5 {
            track(&mut t, i, i);
            pos(&mut t, i, 30, 40);
            assert!(!matches!(sync(&mut t), Some(Action::Up(..))))
        }
        for i in 0..5 {
            track(&mut t, i, -1);
            assert_eq!(sync(&mut t), None)
        }
        track(&mut t, 0, 20);
        assert_eq!(sync(&mut t), Some(Action::Down(30, 40)));
        track(&mut t, 0, -1);
        assert_eq!(sync(&mut t), Some(Action::Up(30, 40)));
    }
    #[test]
    fn dropped_discards_until_report_and_lift() {
        let mut stream = Stream::default();
        assert_eq!(stream.accept(0, 3), Step::Cancel);
        assert_eq!(stream.accept(3, 57), Step::Skip);
        assert_eq!(stream.accept(0, 0), Step::Sync);
        assert_eq!(stream.accept(3, 57), Step::Process);
        let mut t = touch();
        t.resync(0, &[(22, 400, 410)]);
        track(&mut t, 0, -1);
        assert_eq!(sync(&mut t), None);
        track(&mut t, 0, 23);
        assert_eq!(sync(&mut t), Some(Action::Down(400, 410)));
    }
}
