use loom_runtime::controls::speech::{Announcements, BusySpeech};

fn moment(text: &str) -> Option<f64> {
    text.parse().ok()
}

#[test]
fn a_screen_reader_hears_the_same_words_at_the_same_time_as_from_swift() {
    let (mut busy, mut told) = (BusySpeech::default(), Announcements::default());
    for line in include_str!("fixtures/speech.txt").lines() {
        if line == "page" {
            (busy, told) = Default::default();
            continue;
        }
        let [time, frame, flags, added, word, wakes, lines, ends] = line.split('|').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let [is_busy, is_covered, is_cleared] = flags.chars().map(|flag| flag == '1').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let time = moment(time).unwrap();
        busy.follow(frame.parse().unwrap());
        busy.update(is_busy, is_covered, time);
        let said = busy.word().map(|word| word.text(|_| None));
        assert_eq!((said.as_deref().unwrap_or("-"), busy.next()), (word, moment(wakes)), "{line}");
        if is_cleared {
            told.clear();
        }
        added.split_terminator(';').for_each(|text| told.add(text));
        let heard: Vec<_> = told.lines_at(time).map(|(part, text)| format!("{}:{text}", u32::MAX - part)).collect();
        assert_eq!((heard.join(" ").as_str(), told.next()), (lines, moment(ends)), "{line}");
    }
}
