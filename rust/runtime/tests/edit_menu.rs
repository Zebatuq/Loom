use loom_runtime::{
    controls::{
        Point,
        edit_menu::{Correction, EditCommand, EditMenu},
    },
    layout::box_model::Size,
    model::Frame,
};

fn numbers(text: &str) -> Vec<f64> {
    text.split(' ').map(|number| number.parse().unwrap()).collect()
}

fn frame(text: &str) -> Frame {
    let [x, y, width, height] = numbers(text)[..] else { panic!("{text}") };
    Frame { x, y, width, height }
}

#[test]
fn the_menu_of_a_field_is_the_one_of_swift() {
    let recording = include_str!("fixtures/edit-menu.txt");
    let localized = |key: &str| Some(if key == "uRl-iY-unG.title" { "Ausschneiden" } else { key }.to_owned());
    for line in recording.lines() {
        if let Some((height, count)) = line.strip_prefix("room|").and_then(|room| room.split_once('|')) {
            assert_eq!(Correction::guesses_in(height.parse().unwrap()), count.parse::<usize>().unwrap(), "{line}");
            continue;
        }
        let [place, direction, guesses, widths, works, body, anchor, ready, rows, probes] = line.split('|').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        let [width, height, x, y] = numbers(place)[..] else { panic!("{line}") };
        let commands = match guesses.parse() {
            Ok(count) => {
                let guesses = (0..count).map(|index: usize| format!("guess {index}")).collect();
                Correction { range: 0..1, word: "w".into(), guesses }.commands()
            }
            Err(_) => EditCommand::EDITING.to_vec(),
        };
        let works: Vec<_> = commands.iter().zip(works.chars()).filter(|(_, works)| *works == '1').map(|(command, _)| command.clone()).collect();
        let commands = commands.into_iter().map(|command| (command.clone(), command.title(localized))).collect();
        let widest = numbers(widths).into_iter().fold(0., f64::max);
        let menu = EditMenu::new(Point { x, y }, commands, |command| works.contains(command), widest, Size { width, height }, direction == "rtl");
        assert_eq!(menu.frame, frame(body), "{line}");
        assert_eq!([menu.anchor.x, menu.anchor.y], numbers(anchor)[..], "{line}");
        assert_eq!(menu.is_ready(), ready == "ready", "{line}");
        let made: Vec<_> = menu.rows.iter().map(|row| (row.title.as_str(), row.frame)).collect();
        assert_eq!(made, rows.split(',').map(|row| row.split_once(':').unwrap()).map(|(title, at)| (title, frame(at))).collect::<Vec<_>>(), "{line}");
        for probe in probes.split(',') {
            let [x, y, row] = probe.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let hit = menu.row_at(Point { x: x.parse().unwrap(), y: y.parse().unwrap() });
            assert_eq!(hit, row.parse().ok(), "{probe} in {line}");
        }
    }
}
