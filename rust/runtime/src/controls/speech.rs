use std::collections::VecDeque;

const MOST_LINES: usize = 8;
const DELAY: f64 = 0.25;
const STAYS: f64 = 2.;

struct Line {
    part: u32,
    text: String,
    ends: Option<f64>,
}

#[derive(Default)]
pub struct Announcements {
    lines: VecDeque<Line>,
    last: u32,
}

impl Announcements {
    pub fn add(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.last = self.last % 1000 + 1;
        if self.lines.len() == MOST_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(Line { part: u32::MAX - self.last, text: text.into(), ends: None });
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn lines_at(&mut self, time: f64) -> impl Iterator<Item = (u32, &str)> {
        self.lines.retain(|line| line.ends.is_none_or(|end| time < end));
        for line in &mut self.lines {
            line.ends = Some(line.ends.map_or(time + STAYS, |end| end.min(time + STAYS)));
        }
        self.lines.iter().map(|line| (line.part, line.text.as_str()))
    }

    pub fn next(&self) -> Option<f64> {
        self.lines.iter().filter_map(|line| line.ends).min_by(f64::total_cmp)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusyWord {
    Loading,
    Done,
}

impl BusyWord {
    pub fn text(self, localized: impl Fn(&str) -> Option<String>) -> String {
        let (key, english) = match self {
            Self::Loading => ("VoiceOver.Common.Loading", "Loading"),
            Self::Done => ("VoiceOver.Common.Done", "Done"),
        };
        localized(key).filter(|text| text != key).unwrap_or_else(|| english.into())
    }
}

#[derive(Default)]
pub struct BusySpeech {
    is_busy: bool,
    is_spoken: bool,
    starts: Option<f64>,
    ends: Option<f64>,
    word: Option<BusyWord>,
    frame: Option<u32>,
}

impl BusySpeech {
    pub fn word(&self) -> Option<BusyWord> {
        self.word
    }

    pub fn next(&self) -> Option<f64> {
        self.starts.into_iter().chain(self.ends).min_by(f64::total_cmp)
    }

    pub fn follow(&mut self, frame: u32) {
        if self.frame.is_some_and(|last| frame.wrapping_sub(last) > 1) {
            *self = Self::default();
        }
        self.frame = Some(frame);
    }

    pub fn update(&mut self, is_busy: bool, is_covered: bool, time: f64) {
        if self.is_busy != is_busy {
            self.is_busy = is_busy;
            self.starts = is_busy.then_some(time + DELAY);
            if !is_busy && std::mem::take(&mut self.is_spoken) {
                self.word = (!is_covered).then_some(BusyWord::Done);
                self.ends = (!is_covered).then_some(time + STAYS);
            }
        }
        if self.starts.is_some_and(|start| start <= time) {
            self.is_spoken = true;
            (self.word, self.starts, self.ends) = (Some(BusyWord::Loading), None, None);
        }
        if self.ends.is_some_and(|end| end <= time) {
            (self.word, self.ends) = (None, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_announcement_is_told_for_two_seconds_and_only_the_newest_are_kept() {
        let mut told = Announcements::default();
        let at = |told: &mut Announcements, time: f64| -> Vec<(u32, String)> {
            told.lines_at(time).map(|(part, text)| (part, text.to_owned())).collect()
        };
        assert_eq!((at(&mut told, 0.), told.next()), (vec![], None));
        told.add("");
        told.add("Ann");
        let first = at(&mut told, 5.);
        assert_eq!((first.len(), first[0].1.as_str(), told.next()), (1, "Ann", Some(7.)));
        told.add("Ann");
        let both = at(&mut told, 6.);
        assert_eq!((both.len(), &both[0], told.next()), (2, &first[0], Some(7.)));
        assert_ne!(both[0].0, both[1].0);
        assert_eq!([7., 8.].map(|time| at(&mut told, time).len()), [1, 0]);
        (0..20).for_each(|i| told.add(&i.to_string()));
        assert_eq!(at(&mut told, 9.).into_iter().map(|line| line.1).collect::<Vec<_>>(), (12..20).map(|i| i.to_string()).collect::<Vec<_>>());
        told.clear();
        assert_eq!((at(&mut told, 9.), told.next()), (vec![], None));
    }

    #[test]
    fn only_a_wait_that_lasts_is_told_and_then_its_end() {
        let mut busy = BusySpeech::default();
        let mut told = |steps: &[(bool, bool, f64)]| -> Vec<_> {
            steps.iter().map(|&(is_busy, is_covered, time)| {
                busy.update(is_busy, is_covered, time);
                (busy.word(), busy.next())
            }).collect()
        };
        let (loading, done) = (Some(BusyWord::Loading), Some(BusyWord::Done));
        assert_eq!(told(&[(false, false, 0.), (true, false, 1.), (true, false, 1.2), (false, false, 1.24)]), [(None, None), (None, Some(1.25)), (None, Some(1.25)), (None, None)]);
        assert_eq!(told(&[(true, false, 2.), (true, false, 2.25), (true, false, 9.)]), [(None, Some(2.25)), (loading, None), (loading, None)]);
        assert_eq!(told(&[(false, false, 10.), (true, false, 11.), (true, false, 11.25)]), [(done, Some(12.)), (done, Some(11.25)), (loading, None)]);
        assert_eq!(told(&[(false, true, 12.), (true, false, 13.), (true, false, 14.), (false, false, 15.), (false, false, 17.)]), [(None, None), (None, Some(13.25)), (loading, None), (done, Some(17.)), (None, None)]);
    }

    #[test]
    fn a_page_that_was_away_begins_anew() {
        let mut busy = BusySpeech::default();
        for (frame, word) in [(u32::MAX - 1, None), (u32::MAX, Some(BusyWord::Loading)), (0, Some(BusyWord::Loading)), (2, None)] {
            busy.follow(frame);
            busy.update(true, false, if frame == u32::MAX - 1 { 0. } else { 1. });
            assert_eq!(busy.word(), word, "{frame}");
        }
    }

    #[test]
    fn the_words_are_those_of_the_app() {
        let german = |key: &str| (key == "VoiceOver.Common.Done").then(|| "Fertig".to_owned());
        assert_eq!([BusyWord::Loading, BusyWord::Done].map(|word| word.text(german)), ["Loading", "Fertig"]);
        assert_eq!(BusyWord::Done.text(|key| Some(key.into())), "Done");
    }
}
