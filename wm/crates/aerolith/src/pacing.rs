//! When to draw. A display takes a new picture at fixed moments; one that is
//! drawn long before that only makes input and windows look older. So a frame
//! waits until there is just enough time left to draw it.

use std::time::Duration;

/// Time on the monotonic clock.
type At = Duration;

const MARGIN_FIRST: Duration = Duration::from_micros(2000);
const MARGIN_LEAST: Duration = Duration::from_micros(1000);
const MARGIN_STEP: Duration = Duration::from_micros(250);
/// Frames in time before a smaller margin is tried. Doubles with each miss.
const PATIENCE: u32 = 600;
const PATIENCE_MOST: u32 = PATIENCE << 8;
/// Pictures taken long before their time, in a row: the driver makes the times
/// up, and waiting for them would be wrong.
const EARLY_MOST: u32 = 5;

/// One per output.
#[derive(Debug)]
pub struct Pacer {
    interval: Duration,
    /// Last moment the display took a picture, if the next one is predictable.
    vblank: Option<At>,
    /// What drawing takes on the CPU: the worst of late, slowly forgotten.
    cost: Duration,
    /// For everything else: the GPU, the kernel, the display itself.
    margin: Duration,
    patience: u32,
    in_time: u32,
    early: u32,
    /// The picture on its way should be on the screen at this moment.
    target: Option<At>,
    /// When drawing it had to start.
    due: Option<At>,
}

impl Pacer {
    pub fn new(interval: Duration) -> Self {
        Pacer {
            interval,
            vblank: None,
            cost: Duration::ZERO,
            margin: MARGIN_FIRST,
            patience: PATIENCE,
            in_time: 0,
            early: 0,
            target: None,
            due: None,
        }
    }

    /// How long to wait before drawing. `None`: draw now, because waiting wins
    /// nothing or there is no telling when the display takes the picture.
    pub fn wait(&mut self, now: At) -> Option<Duration> {
        let next = self.vblank? + self.interval;
        let due = next - self.needed()?;
        let wait = due.checked_sub(now).filter(|w| !w.is_zero())?;
        (self.target, self.due) = (Some(next), Some(due));
        Some(wait)
    }

    /// The time a picture needs, if that leaves enough to be worth waiting.
    fn needed(&self) -> Option<Duration> {
        let needed = self.cost + self.margin;
        (needed < self.interval * 3 / 4 && self.early < EARLY_MOST).then_some(needed)
    }

    /// How long before the display takes it a picture is drawn.
    pub fn lead(&self) -> Option<Duration> {
        self.vblank.and_then(|_| self.needed())
    }

    /// A picture was drawn between these moments. If it was due earlier, the
    /// time it had to wait for its turn counts too.
    pub fn drawn(&mut self, start: At, end: At) {
        let start = self.due.take().map_or(start, |due| due.min(start));
        let took = end.saturating_sub(start).min(self.interval);
        self.cost = took.max(self.cost - self.cost / 16);
    }

    /// There was nothing new to show, or it could not be shown.
    pub fn not_shown(&mut self) {
        self.target = None;
    }

    /// The display took a picture. `None` if it did not say when, or if it
    /// does not do so at fixed moments. Returns whether the picture was late.
    pub fn shown(&mut self, at: Option<At>, interval: Duration) -> bool {
        if interval != self.interval {
            *self = Pacer::new(interval);
        }
        self.vblank = at;
        let target = self.target.take();
        let Some(at) = at else {
            return false;
        };
        let target = match target {
            Some(target) => target,
            // Try again some time after it became too little to wait for.
            None if self.needed().is_none() => at,
            None => return false,
        };
        if self.early < EARLY_MOST {
            let early = at + interval / 4 < target;
            self.early = if early { self.early + 1 } else { 0 };
        }
        if at > target + interval / 2 {
            self.in_time = 0;
            self.patience = (self.patience * 2).min(PATIENCE_MOST);
            self.margin = (self.margin + 2 * MARGIN_STEP).min(interval);
            return true;
        }
        self.in_time += 1;
        if self.in_time >= self.patience {
            self.in_time = 0;
            self.margin = (self.margin - MARGIN_STEP).max(MARGIN_LEAST);
        }
        false
    }

    /// The display was off or away: nothing is known about its next moment.
    pub fn forget(&mut self) {
        (self.vblank, self.target, self.due) = (None, None, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ60: Duration = Duration::from_nanos(16_666_667);
    const HZ240: Duration = Duration::from_nanos(4_166_667);
    const START: At = Duration::from_secs(100);

    fn us(us: u64) -> Duration {
        Duration::from_micros(us)
    }
    fn draw(p: &mut Pacer, took: Duration) {
        p.drawn(START, START + took);
    }

    #[test]
    fn draws_just_before_the_display_needs_it() {
        let mut p = Pacer::new(HZ60);
        assert_eq!(p.wait(START), None, "no vblank seen yet");
        draw(&mut p, us(500));
        p.shown(Some(START), HZ60);
        assert_eq!(
            p.wait(START + us(100)),
            Some(HZ60 - us(500) - us(2000) - us(100))
        );
        // Too late for this refresh, or long ago: at once.
        assert_eq!(p.wait(START + HZ60 - us(1000)), None);
        assert_eq!(p.wait(START + HZ60 * 50), None);
    }

    #[test]
    fn no_waiting_without_a_rhythm_or_when_drawing_is_slow() {
        let mut p = Pacer::new(HZ240);
        p.shown(None, HZ240);
        assert_eq!(p.wait(START), None);
        p.shown(Some(START), HZ240);
        assert!(p.wait(START).is_some());
        draw(&mut p, us(1200));
        assert_eq!(p.wait(START), None);
        // One slow frame is forgotten after a while.
        for _ in 0..20 {
            draw(&mut p, us(200));
        }
        assert!(p.wait(START).is_some());
        p.forget();
        assert_eq!(p.wait(START), None);
    }

    /// Redraws that turn out empty say nothing about being late.
    #[test]
    fn empty_redraws_do_not_count() {
        let mut p = Pacer::new(HZ240);
        let mut at = START;
        for _ in 0..50 {
            assert!(!p.shown(Some(at), HZ240));
            assert!(p.wait(at + us(100)).is_some());
            draw(&mut p, us(300));
            p.not_shown();
            at += HZ240 * 200; // The next picture comes after a pause.
        }
        assert_eq!(p.margin, MARGIN_FIRST);
    }

    /// A display that needs 1.6 ms: misses get rare, and the wait stays long.
    #[test]
    fn finds_the_margin_the_display_needs() {
        let mut p = Pacer::new(HZ240);
        let (mut at, mut late, mut late_at_the_end) = (START, 0, 0);
        let frames = 200_000;
        for frame in 0..frames {
            p.shown(Some(at), HZ240);
            let wait = p.wait(at).expect("worth waiting");
            p.drawn(at + wait, at + wait + us(300));
            let left = HZ240 - wait - us(300);
            let missed = left < us(1600);
            at += HZ240 * if missed { 2 } else { 1 };
            late += missed as u32;
            late_at_the_end += (missed && frame > frames / 2) as u32;
            assert!(p.margin <= us(2500), "{:?}", p.margin);
        }
        assert!(late <= 10, "{late}");
        assert!(late_at_the_end <= 1, "{late_at_the_end}");
    }

    /// Something else kept the program busy when it was time to draw.
    #[test]
    fn a_late_start_counts() {
        let mut p = Pacer::new(HZ60);
        p.shown(Some(START), HZ60);
        let due = START + p.wait(START).unwrap();
        p.drawn(due + us(3000), due + us(3500));
        p.shown(Some(START + HZ60), HZ60);
        assert_eq!(p.wait(START + HZ60), Some(HZ60 - us(3500) - us(2000)));
    }

    /// A busy GPU made every picture late for a while.
    #[test]
    fn recovers_when_the_display_is_in_time_again() {
        let mut p = Pacer::new(HZ240);
        let mut at = START;
        p.shown(Some(at), HZ240);
        while p.wait(at).is_some() {
            at += HZ240 * 2;
            assert!(p.shown(Some(at), HZ240));
        }
        let mut frames = 0;
        while p.wait(at).is_none() {
            at += HZ240;
            p.shown(Some(at), HZ240);
            frames += 1;
        }
        assert!((1_000..40_000).contains(&frames), "{frames}");
    }

    #[test]
    fn does_not_trust_times_that_cannot_be_right() {
        let mut p = Pacer::new(HZ240);
        let mut at = START;
        p.shown(Some(at), HZ240);
        for _ in 0..EARLY_MOST {
            at += p.wait(at).expect("nothing wrong yet");
            p.shown(Some(at), HZ240); // As soon as it was drawn.
        }
        assert_eq!(p.wait(at), None);
        assert_eq!(p.lead(), None);
    }

    #[test]
    fn another_refresh_rate_starts_over() {
        let mut p = Pacer::new(HZ60);
        draw(&mut p, us(9000));
        p.shown(Some(START), HZ240);
        assert!(p.wait(START).is_some());
    }
}
