use std::{fs, path::PathBuf};

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone};
use crossterm::event::KeyCode;
use ratatui::{backend::TestBackend, text::Span, Terminal};
use uuid::Uuid;

use crate::{
    app::App,
    handle_key,
    models::{Category, PomodoroType, Priority},
    storage::Storage,
    ui,
};

/// The app with its data in a temporary folder, on a Thursday afternoon.
struct Session {
    app: App,
    folder: PathBuf,
}

impl Session {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("termflow-test-{}", Uuid::new_v4()));
        fs::create_dir(&folder).unwrap();
        let mut app = App::new(Storage::at(folder.join("termflow_data.json"))).unwrap();
        app.show_welcome = false;
        app.tick(day(12));
        Self { app, folder }
    }

    /// `\n` is Enter, `\t` is Tab and `\x1b` is Esc. A second goes by before each key.
    fn press(&mut self, keys: &str) {
        for key in keys.chars() {
            self.app.tick(self.app.now + Duration::seconds(1));
            let code = match key {
                '\n' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                '\x1b' => KeyCode::Esc,
                c => KeyCode::Char(c),
            };
            handle_key(&mut self.app, code);
        }
    }

    fn add(&mut self, title: &str, category: Category) {
        self.app.new_task_category = category;
        self.press(&format!("n{title}\n"));
    }

    fn screen(&self, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| ui::draw(f, &self.app)).unwrap();

        let mut text = String::new();
        for row in terminal.backend().buffer().content.chunks(width as usize) {
            let mut line = String::new();
            let mut covered = 0;
            for cell in row {
                // A wide character also owns the cell after it.
                if covered == 0 {
                    line.push_str(cell.symbol());
                    covered = Span::raw(cell.symbol()).width();
                }
                covered = covered.saturating_sub(1);
            }
            text.push_str(line.trim_end());
            text.push('\n');
        }
        text
    }

    /// What the list shows at 80x24: the title behind the `>`, and every task row.
    fn list(&self) -> (Option<String>, Vec<String>) {
        let screen = self.screen(80, 24);
        let rows: Vec<&str> = screen
            .lines()
            .map(|line| line.trim_matches(|c| c == '│' || c == ' '))
            .filter(|line| line.contains(['□', '◐', '☑']))
            .collect();
        let highlighted = rows.iter().find_map(|row| row.strip_prefix("> ")).map(|row| row[4..].to_string());
        (highlighted, rows.iter().map(|row| row.trim_start_matches("> ").to_string()).collect())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Half past two on a day in March 2026. The 9th is a Monday.
fn day(day: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 3, day, 14, 30, 0).unwrap()
}

/// Two categories, added so that the order they were typed in isn't the order on the screen.
fn two_categories() -> Session {
    let mut session = Session::new();
    session.add("Write lab report", Category::Work);
    session.add("Buy milk", Category::Personal);
    session.add("Answer email", Category::Work);
    session.add("Water the plants", Category::Personal);
    session
}

#[test]
fn space_changes_the_highlighted_row_and_no_other() {
    let mut session = two_categories();
    for _ in 0..4 {
        session.press("j");
        let (highlighted, before) = session.list();
        session.press(" ");
        let (_, after) = session.list();

        let changed: Vec<_> = before.iter().filter(|row| !after.contains(row)).collect();
        assert_eq!(changed, [&format!("□ {}", highlighted.unwrap())]);
    }
}

#[test]
fn delete_removes_the_highlighted_row_and_no_other() {
    let mut session = two_categories();
    session.press("jj");
    while let (Some(highlighted), before) = session.list() {
        session.press("d");
        let (_, after) = session.list();

        let gone: Vec<_> = before.iter().filter(|row| !after.contains(row)).collect();
        assert_eq!(gone, [&format!("□ {highlighted}")]);
    }
    assert!(session.app.tasks.is_empty());
}

#[test]
fn the_highlight_stays_on_its_task_when_rows_move() {
    let mut session = two_categories();
    session.press("jjj");
    let (highlighted, _) = session.list();
    assert_eq!(highlighted.as_deref(), Some("Write lab report"));

    session.add("Call the bike shop", Category::Personal);
    session.add("Pay the phone bill", Category::Finance);
    assert_eq!(session.list().0, highlighted);
}

#[test]
fn keys_follow_the_highlight_through_a_search() {
    let mut session = two_categories();
    session.press("j/water\n");
    assert_eq!(session.list(), (Some("Water the plants".into()), vec!["□ Water the plants".into()]));

    session.press(" ");
    assert_eq!(session.list().1, ["◐ Water the plants"]);

    // The search is still on after the delete, so "Buy milk" stays hidden.
    session.press("/w\nd");
    assert_eq!(session.list().1, ["□ Write lab report", "□ Answer email"]);

    session.press("\x1b");
    assert_eq!(session.list().1, ["□ Buy milk", "□ Write lab report", "□ Answer email"]);
}

#[test]
fn a_long_list_scrolls_with_the_highlight() {
    let mut session = Session::new();
    for i in 0..40 {
        session.add(&format!("Task {i:02}"), if i % 3 == 0 { Category::Work } else { Category::Personal });
    }
    for key in ["j"; 40].iter().chain(&["k"; 40]) {
        session.press(key);
        assert!(session.list().0.is_some(), "the highlighted row is off the screen");
    }
}

#[test]
fn a_finished_pomodoro_is_saved_on_its_task() {
    let mut session = two_categories();
    session.press("jjjp");
    // The 25 minutes are up.
    session.app.pomodoro_timer.total_duration = std::time::Duration::ZERO;
    session.app.tick(day(12) + Duration::minutes(26));

    // Read back from disk, because the app is still running.
    let saved = Storage::at(session.folder.join("termflow_data.json")).load().unwrap();
    let minutes = saved.tasks.values().map(|task| (task.title.as_str(), task.get_total_pomodoro_time()));
    assert_eq!(minutes.filter(|(_, minutes)| *minutes > 0).collect::<Vec<_>>(), [("Write lab report", 25)]);
}

#[test]
fn a_stopped_pomodoro_does_not_count() {
    let mut session = two_categories();
    session.press("jps");
    assert_eq!(session.app.get_pomodoro_stats(), (0, 0, 0));
}

#[test]
fn going_past_done_takes_the_task_off_the_count() {
    let mut session = two_categories();
    session.press("j  ");
    assert_eq!((session.app.stats.total_tasks_completed, session.app.stats.current_streak), (1, 1));

    session.press(" ");
    assert_eq!((session.app.stats.total_tasks_completed, session.app.stats.current_streak), (0, 0));
}

#[test]
fn making_a_category_keeps_the_title_already_typed() {
    let mut session = Session::new();
    // Five Tabs past Personal is "New category", then a name, an icon and a colour.
    session.press("nPlant the tomatoes\t\t\t\t\t\t\nGarden\n\n\n");
    assert!(session.screen(80, 24).contains("Plant the tomatoes"));

    session.press("\n");
    let (_, rows) = session.list();
    assert_eq!(rows, ["□ Plant the tomatoes"]);
    assert!(session.screen(80, 24).contains("Garden"));
}

#[test]
fn a_damaged_file_is_never_written_over() {
    let session = Session::new();
    let (data, backup) = (session.folder.join("termflow_data.json"), session.folder.join("termflow_data.bak"));
    fs::write(&data, "{\"tasks\": {").unwrap();
    fs::write(&backup, "the save before").unwrap();

    let error = App::new(Storage::at(data.clone())).unwrap_err().to_string();
    assert!(error.contains("termflow_data.bak"), "{error}");
    assert_eq!(fs::read_to_string(&data).unwrap(), "{\"tasks\": {");
    assert_eq!(fs::read_to_string(&backup).unwrap(), "the save before");
}

#[test]
fn the_heatmap_puts_each_day_under_its_weekday() {
    for date in 9..16 {
        let mut session = two_categories();
        session.app.tick(day(date));
        session.press("j  s");

        let screen = session.screen(80, 24);
        let weekdays = screen.lines().find(|line| line.contains("Mon Tue")).unwrap();
        let this_week = screen.lines().find(|line| line.contains("Mar 09")).unwrap();
        let column = |line: &str, text: &str| line.rfind(text).map(|at| line[..at].chars().count());
        let weekday = session.app.now.format("%a").to_string();
        assert_eq!(column(this_week, "░░"), column(weekdays, &weekday), "{weekday}");
    }
}

/// Seven tasks in three categories, a month of finished ones and two Pomodoros today.
fn a_few_weeks_in() -> Session {
    let mut session = Session::new();
    session.add("Read chapter 10 of the Rust book", Category::Learning);
    session.add("Practice problems for Friday", Category::Learning);
    session.add("Book the dentist", Category::Health);
    session.add("Buy milk", Category::Personal);
    session.add("Return the library books", Category::Personal);
    session.add("Call the bike shop", Category::Personal);
    session.add("Back up the laptop", Category::Personal);

    let date = |month, day| NaiveDate::from_ymd_opt(2026, month, day).unwrap();
    let finished = [(date(2, 13), 1), (date(2, 18), 2), (date(2, 24), 4), (date(3, 2), 3), (date(3, 5), 7), (date(3, 10), 2), (date(3, 11), 3)];
    session.app.stats.daily_completions.extend(finished);
    session.app.stats.total_tasks_created += 22;
    session.app.stats.total_tasks_completed += 22;

    let chapter = session.app.tasks.get_mut(&session.app.filtered_tasks[1]).unwrap();
    chapter.priority = Priority::High;
    for minutes_ago in [90, 45] {
        chapter.start_pomodoro(PomodoroType::Work, 25, day(12) - Duration::minutes(minutes_ago));
        chapter.complete_pomodoro();
    }

    // Finish the dentist and the milk, and get started on the chapter.
    session.press("j  j jj  k");
    session
}

#[test]
fn the_main_screens_match_the_files() {
    for (name, keys) in [("list", ""), ("pomodoro", "p"), ("time-blocking", "T2T1T"), ("statistics", "s"), ("insights", "i")] {
        let mut session = a_few_weeks_in();
        session.press(keys);
        session.app.pomodoro_timer.remaining_time = std::time::Duration::from_secs(17 * 60 + 20);
        let drawn = format!("{}\n{}", session.screen(80, 24), session.screen(120, 30));

        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("screens").join(name).with_extension("txt");
        if std::env::var_os("UPDATE_SCREENS").is_some() {
            fs::write(&file, &drawn).unwrap();
        }
        let expected = fs::read_to_string(&file).unwrap_or_default().replace("\r\n", "\n");
        assert!(
            drawn == expected,
            "The {name} screen is not what screens/{name}.txt shows. If the change is meant, run \
             UPDATE_SCREENS=1 cargo test and commit the file.\n{drawn}"
        );
    }
}

#[test]
fn the_other_windows_fit_at_both_sizes() {
    for (keys, last_line) in [("w", "Press any key to start"), ("n\t", "New category"), ("nBuy milk", "on the list already"), ("jf", "Esc back to the list")] {
        let mut session = two_categories();
        session.app.new_task_category = Category::Personal;
        session.press(keys);
        for (width, height) in [(80, 24), (120, 30)] {
            let screen = session.screen(width, height);
            assert!(screen.contains(last_line), "{last_line:?} is cut off at {width}x{height}\n{screen}");
        }
    }
}
