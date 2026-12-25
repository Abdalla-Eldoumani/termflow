use chrono::{Datelike, Duration};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};
use std::collections::BTreeMap;

use crate::{
    app::{App, InputMode},
    models::{Priority, TaskStatus, CUSTOM_COLORS},
    theme::ThemeColors,
};

pub fn draw(f: &mut Frame, app: &App) {
    let colors = app.get_theme_colors();
    f.render_widget(Block::default().style(base(&colors)), f.size());
    let area = f.size().inner(&Margin::new(1, 1));

    if app.should_show_welcome() {
        draw_welcome(f, &colors, area);
        return;
    }
    match app.input_mode {
        InputMode::Statistics => draw_statistics(f, app, &colors, area),
        InputMode::Insights => draw_insights(f, app, &colors, area),
        InputMode::FocusMode => draw_focus(f, app, &colors, area),
        _ => {
            let [header, list, keys] =
                Layout::vertical([Constraint::Length(2), Constraint::Min(0), Constraint::Length(3)]).areas(area);
            draw_header(f, app, &colors, header);
            draw_task_list(f, app, &colors, list);
            draw_key_box(f, app, &colors, keys);
        }
    }
    match app.input_mode {
        InputMode::Insert => draw_new_task(f, app, &colors),
        InputMode::SelectCategory => draw_category_picker(f, app, &colors),
        InputMode::CreateCategory => draw_new_category(f, app, &colors),
        InputMode::PomodoroTimer => draw_pomodoro(f, app, &colors),
        InputMode::TimeBlocking => draw_time_blocking(f, app, &colors),
        _ => {}
    }
}

fn base(colors: &ThemeColors) -> Style {
    Style::default().fg(colors.text).bg(colors.background)
}

fn bold(color: Color) -> Style {
    Style::default().fg(color).add_modifier(Modifier::BOLD)
}

fn panel(title: &str, border: Color) -> Block<'_> {
    Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border))
}

/// A window over the middle of the screen, sized in columns and rows. Returns the space inside its border.
fn popup(f: &mut Frame, title: &str, (width, height): (u16, u16), border: Color, colors: &ThemeColors) -> Rect {
    let screen = f.size();
    let (width, height) = (width.min(screen.width), height.min(screen.height));
    let area = Rect::new((screen.width - width) / 2, (screen.height - height) / 2, width, height);
    let block = panel(title, border).style(base(colors));
    let inner = block.inner(area);

    f.render_widget(Clear, area);
    f.render_widget(block, area);
    inner
}

fn bar(filled: usize, width: usize, color: Color) -> [Span<'static>; 2] {
    let filled = filled.min(width);
    [
        Span::styled("█".repeat(filled), Style::default().fg(color)),
        Span::styled("░".repeat(width - filled), Style::default().fg(Color::DarkGray)),
    ]
}

fn count(n: u32, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// One line of typed text with the cursor after it. Text wider than the line scrolls left.
fn draw_input(f: &mut Frame, text: &str, area: Rect) {
    let width = Span::raw(text).width() as u16;
    let scroll = (width + 1).saturating_sub(area.width);
    f.render_widget(Paragraph::new(text).scroll((0, scroll)), area);
    f.set_cursor(area.x + width - scroll, area.y);
}

fn draw_header(f: &mut Frame, app: &App, colors: &ThemeColors, area: Rect) {
    let [title, progress] = Layout::vertical([Constraint::Length(1); 2]).areas(area);
    f.render_widget(Paragraph::new(Line::styled("TermFlow", bold(colors.primary))), title);

    let (completed, total, percentage) = app.get_completion_stats();
    if total == 0 {
        return;
    }
    let mut summary = format!("{completed} of {total} done");
    if app.finished_today() > 0 {
        summary += &format!(", {} finished today", app.finished_today());
    }
    if app.stats.current_streak > 0 {
        summary += &format!(", {}-day streak", app.stats.current_streak);
    }
    f.render_widget(Paragraph::new(summary).alignment(Alignment::Right), title);

    let width = progress.width.saturating_sub(5) as usize;
    let mut line = Line::from(bar(percentage as usize * width / 100, width, colors.success).to_vec());
    line.spans.push(Span::raw(format!("{percentage:>4.0}%")));
    f.render_widget(Paragraph::new(line), progress);
}

fn draw_task_list(f: &mut Frame, app: &App, colors: &ThemeColors, area: Rect) {
    let title = if app.search.is_empty() { "Tasks".to_string() } else { format!("Tasks matching \"{}\"", app.search) };
    let mut block = panel(&title, colors.border);
    if let Some(message) = &app.message {
        block = block.title_bottom(Line::styled(message.as_str(), bold(colors.accent)));
    }

    if app.filtered_tasks.is_empty() {
        let text = if app.search.is_empty() { "No tasks yet. Press n to add one." } else { "Nothing matches. Esc clears the search." };
        f.render_widget(Paragraph::new(text).block(block), area);
        return;
    }

    let mut items = Vec::new();
    let mut highlighted = None;
    let mut category = None;
    for task in app.filtered_tasks.iter().filter_map(|id| app.tasks.get(id)) {
        if category != Some(&task.category) {
            if category.is_some() {
                items.push(ListItem::new(""));
            }
            items.push(ListItem::new(Line::from(vec![
                Span::raw(format!("{} ", task.category.icon())),
                Span::styled(
                    task.category.display_name(),
                    bold(task.category.color()).add_modifier(Modifier::UNDERLINED),
                ),
            ])));
            category = Some(&task.category);
        }

        let is_highlighted = app.selected_task == Some(task.id);
        if is_highlighted {
            highlighted = Some(items.len());
        }
        let status_symbol = match task.status {
            TaskStatus::Todo => "□",
            TaskStatus::InProgress => "◐",
            TaskStatus::Done => "☑",
        };
        let priority_color = match task.priority {
            Priority::High => Color::Red,
            Priority::Medium => Color::Yellow,
            Priority::Low => Color::Green,
        };
        let mut content = vec![
            Span::raw(if is_highlighted { "> " } else { "  " }),
            Span::raw(format!("{} ", status_symbol)),
            Span::styled(&task.title, Style::default().fg(priority_color)),
        ];

        if let Some(days) = task.days_until_due() {
            let due_text = match days {
                0 => "Today".to_string(),
                1 => "Tomorrow".to_string(),
                -1 => "Yesterday".to_string(),
                d if d < 0 => format!("{}d overdue", -d),
                d => format!("{}d", d),
            };
            let due_color = if task.is_overdue() {
                Color::Red
            } else if days <= 1 {
                Color::Yellow
            } else {
                Color::Gray
            };
            content.push(Span::raw("  "));
            content.push(Span::styled(due_text, Style::default().fg(due_color)));
        }
        items.push(ListItem::new(Line::from(content)));
    }

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().bg(Color::DarkGray).add_modifier(Modifier::BOLD));
    // The state scrolls the list until the highlighted row is on the screen.
    f.render_stateful_widget(list, area, &mut ListState::default().with_selected(highlighted));
}

fn draw_key_box(f: &mut Frame, app: &App, colors: &ThemeColors, area: Rect) {
    let block = panel("", colors.border);
    let inner = block.inner(area);
    f.render_widget(block, area);

    if app.input_mode == InputMode::Search {
        let hints = key_hints(app, colors, inner.width);
        let [query, keys] =
            Layout::horizontal([Constraint::Min(0), Constraint::Length(hints.width() as u16 + 1)]).areas(inner);
        draw_input(f, &format!("/{}", app.search), query);
        f.render_widget(Paragraph::new(hints).alignment(Alignment::Right), keys);
    } else {
        f.render_widget(Paragraph::new(key_hints(app, colors, inner.width)), inner);
    }
}

/// The keys that work right now, most useful first, as many as fit in `width`.
fn key_hints(app: &App, colors: &ThemeColors, width: u16) -> Line<'static> {
    let hints: &[(&str, &str)] = match app.input_mode {
        InputMode::Normal => &[
            ("n", "new"),
            ("Space", "status"),
            ("d", "delete"),
            ("/", "search"),
            ("p", "Pomodoro"),
            ("w", "all keys"),
            ("q", "quit"),
            ("s", "statistics"),
            ("i", "insights"),
            ("T", "time block"),
        ],
        InputMode::Insert => &[("Enter", "save"), ("Tab", "category"), ("Esc", "cancel")],
        InputMode::SelectCategory => &[("Tab", "next"), ("Enter", "choose"), ("Esc", "back")],
        InputMode::CreateCategory => &[("Enter", "next"), ("Tab", "change"), ("Esc", "cancel")],
        InputMode::Search => &[("Enter", "keep the filter"), ("Esc", "clear it")],
        InputMode::PomodoroTimer => &[("Space", "pause or resume"), ("s", "stop")],
        InputMode::TimeBlocking => &[("1 to 4", "block out the time"), ("Esc", "cancel")],
        InputMode::FocusMode => &[("p", "start a Pomodoro"), ("Esc", "back to the list")],
        InputMode::Statistics | InputMode::Insights => &[("Esc", "back to the list")],
    };

    let mut line = Line::default();
    for (key, action) in hints {
        let gap = if line.spans.is_empty() { "" } else { "  " };
        let hint = [Span::raw(gap), Span::styled(*key, bold(colors.accent)), Span::raw(format!(" {action}"))];
        if line.width() + hint.iter().map(Span::width).sum::<usize>() > width as usize {
            break;
        }
        line.spans.extend(hint);
    }
    line
}

fn draw_welcome(f: &mut Frame, colors: &ThemeColors, area: Rect) {
    let logo = [
        "████████╗███████╗██████╗ ███╗   ███╗███████╗██╗      ██████╗ ██╗    ██╗",
        "╚══██╔══╝██╔════╝██╔══██╗████╗ ████║██╔════╝██║     ██╔═══██╗██║    ██║",
        "   ██║   █████╗  ██████╔╝██╔████╔██║█████╗  ██║     ██║   ██║██║ █╗ ██║",
        "   ██║   ██╔══╝  ██╔══██╗██║╚██╔╝██║██╔══╝  ██║     ██║   ██║██║███╗██║",
        "   ██║   ███████╗██║  ██║██║ ╚═╝ ██║██║     ███████╗╚██████╔╝╚███╔███╔╝",
        "   ╚═╝   ╚══════╝╚═╝  ╚═╝╚═╝     ╚═╝╚═╝     ╚══════╝ ╚═════╝  ╚══╝╚══╝ ",
    ];
    let keys = [
        ("n", "add a task", "p", "start a Pomodoro on the task"),
        ("j k", "move the highlight", "b", "take a break"),
        ("Space", "to do, in progress, done", "T", "block out time for the task"),
        ("d", "delete the task", "f", "show only the task"),
        ("/", "search", "s", "statistics"),
        ("t", "next colour theme", "i", "insights"),
        ("e", "export to JSON", "w", "this screen"),
        ("", "", "q", "save and quit"),
    ];

    let mut lines: Vec<Line> = logo.iter().map(|row| Line::styled(*row, bold(colors.primary))).collect();
    lines.push(Line::raw(""));
    lines.push(Line::raw("A to-do list and a Pomodoro timer, all from the keyboard."));
    lines.push(Line::raw(""));
    for (left, left_action, right, right_action) in keys {
        lines.push(Line::from(vec![
            Span::styled(format!("{left:<7}"), bold(colors.accent)),
            Span::raw(format!("{left_action:<28}")),
            Span::styled(format!("{right:<4}"), bold(colors.accent)),
            Span::raw(format!("{right_action:<28}")),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("Press any key to start", bold(colors.primary)));

    let height = (lines.len() as u16).min(area.height);
    let area = Rect { y: area.y + (area.height - height) / 2, height, ..area };
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
}

fn draw_new_task(f: &mut Frame, app: &App, colors: &ThemeColors) {
    let category = &app.new_task_category;
    let title = format!("New task in {} {}", category.icon(), category.display_name());
    let inner = popup(f, &title, (64, 4), category.color(), colors);
    let [input, warning] = Layout::vertical([Constraint::Length(1); 2]).areas(inner);

    draw_input(f, &app.input_buffer, input);
    if app.check_duplicate_task(&app.input_buffer, category) {
        f.render_widget(Paragraph::new("That task is on the list already.").style(bold(colors.accent)), warning);
    }
}

fn draw_category_picker(f: &mut Frame, app: &App, colors: &ThemeColors) {
    let mut items: Vec<ListItem> = app
        .get_all_categories()
        .iter()
        .map(|category| {
            ListItem::new(Line::from(vec![
                Span::raw(format!("{} ", category.icon())),
                Span::styled(category.display_name(), bold(category.color())),
            ]))
        })
        .collect();
    items.push(ListItem::new("+  New category"));

    let inner = popup(f, "Category", (40, items.len() as u16 + 2), colors.border, colors);
    let list = List::new(items)
        .highlight_symbol("> ")
        .highlight_style(Style::default().bg(Color::DarkGray).add_modifier(Modifier::BOLD));
    f.render_stateful_widget(list, inner, &mut ListState::default().with_selected(Some(app.category_selection)));
}

fn draw_new_category(f: &mut Frame, app: &App, colors: &ThemeColors) {
    let new_category = &app.custom_category_data;
    let title = match app.custom_category_step {
        0 => "New category, 1 of 3: name",
        1 => "New category, 2 of 3: icon",
        _ => "New category, 3 of 3: colour, or press 1 to 7",
    };
    let inner = popup(f, title, (66, 3), colors.border, colors);

    match app.custom_category_step {
        0 => draw_input(f, &new_category.name, inner),
        1 => {
            let icons = App::get_emoji_options();
            let start = new_category.icon_selection.saturating_sub(3).min(icons.len() - 7);
            let row: String = icons
                .iter()
                .enumerate()
                .skip(start)
                .take(7)
                .map(|(i, icon)| if i == new_category.icon_selection { format!("[{icon}] ") } else { format!(" {icon}  ") })
                .collect();
            f.render_widget(Paragraph::new(row).alignment(Alignment::Center), inner);
        }
        _ => {
            let row: Vec<Span> = CUSTOM_COLORS
                .iter()
                .enumerate()
                .map(|(i, (name, color))| {
                    let text = if i == new_category.color_index as usize { format!("[{name}] ") } else { format!(" {name}  ") };
                    Span::styled(text, bold(*color))
                })
                .collect();
            f.render_widget(Paragraph::new(Line::from(row)).alignment(Alignment::Center), inner);
        }
    }
}

fn draw_pomodoro(f: &mut Frame, app: &App, colors: &ThemeColors) {
    let inner = popup(f, "Pomodoro", (60, 9), colors.error, colors);
    let timer = &app.pomodoro_timer;
    let task = app.timer_task_id.and_then(|id| app.tasks.get(&id));
    let (sessions, minutes, today) = app.get_pomodoro_stats();
    let width = inner.width.saturating_sub(4) as usize;
    let filled = timer.get_progress_percentage() as usize * width / 100;

    let lines = vec![
        Line::styled(
            format!("{}{}", timer.get_session_display_name(), if timer.is_paused { ", paused" } else { "" }),
            bold(colors.primary),
        ),
        Line::raw(task.map_or("", |task| task.title.as_str())),
        Line::raw(""),
        Line::styled(timer.get_remaining_time_formatted(), bold(colors.text)),
        Line::from(bar(filled, width, colors.error).to_vec()),
        Line::raw(""),
        Line::raw(format!("{} so far, {}. {} today.", count(sessions, "Pomodoro"), count(minutes, "minute"), today)),
    ];
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), inner);
}

fn draw_time_blocking(f: &mut Frame, app: &App, colors: &ThemeColors) {
    let inner = popup(f, "Time blocking", (60, 13), colors.secondary, colors);
    let task = app.get_selected_task().map_or("No task is highlighted.", |task| task.title.as_str());

    let mut lengths = Line::default();
    for (key, minutes) in [("1", 25), ("2", 45), ("3", 60), ("4", 90)] {
        lengths.spans.push(Span::styled(key, bold(colors.accent)));
        lengths.spans.push(Span::raw(format!(" {minutes} minutes  ")));
    }
    let mut lines = vec![
        Line::styled(task, bold(colors.primary)),
        Line::raw(""),
        lengths,
        Line::raw("The block starts five minutes from now."),
        Line::raw(""),
        Line::styled("Coming up", bold(colors.text)),
    ];

    let blocks = app.get_upcoming_time_blocks();
    if blocks.is_empty() {
        lines.push(Line::raw("Nothing yet."));
    }
    for (start, minutes, title) in blocks {
        lines.push(Line::raw(format!("{}  {minutes} min  {title}", start.format("%H:%M"))));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_cards(f: &mut Frame, cards: [(&str, String); 4], colors: &ThemeColors, area: Rect) {
    let columns: [Rect; 4] = Layout::horizontal([Constraint::Ratio(1, 4); 4]).areas(area);
    for ((label, value), column) in cards.into_iter().zip(columns) {
        let text = vec![Line::raw(label), Line::styled(value, bold(colors.success))];
        let card = Paragraph::new(text).alignment(Alignment::Center).block(panel("", colors.border));
        f.render_widget(card, column);
    }
}

fn draw_statistics(f: &mut Frame, app: &App, colors: &ThemeColors, area: Rect) {
    let [title, cards, panels, keys] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(4), Constraint::Min(0), Constraint::Length(1)])
            .areas(area);
    let [categories, heatmap] = Layout::horizontal([Constraint::Min(0), Constraint::Length(38)]).areas(panels);

    f.render_widget(Paragraph::new(Line::styled("Statistics", bold(colors.primary))), title);
    let cards_text = [
        ("Added", count(app.stats.total_tasks_created as u32, "task")),
        ("Finished", count(app.stats.total_tasks_completed as u32, "task")),
        ("Streak", count(app.stats.current_streak, "day")),
        ("Best streak", count(app.stats.longest_streak, "day")),
    ];
    draw_cards(f, cards_text, colors, cards);
    draw_category_breakdown(f, app, colors, categories);
    draw_heatmap(f, app, colors, heatmap);
    f.render_widget(Paragraph::new(key_hints(app, colors, keys.width)), keys);
}

fn draw_category_breakdown(f: &mut Frame, app: &App, colors: &ThemeColors, area: Rect) {
    let mut category_counts: BTreeMap<String, usize> = BTreeMap::new();
    for task in app.tasks.values() {
        *category_counts.entry(task.category.display_name()).or_insert(0) += 1;
    }

    let block = panel("Tasks by category", colors.border);
    let width = block.inner(area).width.saturating_sub(23) as usize;
    let lines: Vec<Line> = category_counts
        .iter()
        .map(|(category, tasks)| {
            let share = *tasks as f32 / app.tasks.len() as f32;
            let mut line = Line::raw(format!("{category:<12.12} "));
            line.spans.extend(bar(((share * width as f32) as usize).max(1), width, colors.success));
            line.spans.push(Span::raw(format!("{:>4.0}% {tasks:>4}", share * 100.0)));
            line
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(block), area);
}

/// One row per calendar week, Monday first, ending with this week.
fn draw_heatmap(f: &mut Frame, app: &App, colors: &ThemeColors, area: Rect) {
    let today = app.now.date_naive();
    let this_monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);

    let mut lines = vec![Line::raw("       Mon Tue Wed Thu Fri Sat Sun")];
    for weeks_ago in (0..5).rev() {
        let monday = this_monday - Duration::weeks(weeks_ago);
        let mut line = Line::raw(monday.format("%b %d ").to_string());
        for day in monday.iter_days().take(7).take_while(|day| *day <= today) {
            let (symbol, color) = match app.stats.daily_completions.get(&day).unwrap_or(&0) {
                0 => ("· ", Color::Gray),
                1..=2 => ("░░", Color::Green),
                3..=5 => ("▒▒", Color::Yellow),
                _ => ("██", Color::Red),
            };
            line.spans.push(Span::styled(format!("{symbol}  "), Style::default().fg(color)));
        }
        lines.push(line);
    }
    lines.push(Line::raw(""));
    lines.push(Line::raw("· none  ░░ 1-2  ▒▒ 3-5  ██ 6+"));

    f.render_widget(Paragraph::new(lines).block(panel("Finished, last five weeks", colors.border)), area);
}

fn draw_insights(f: &mut Frame, app: &App, colors: &ThemeColors, area: Rect) {
    let [title, cards, suggestions, bottom, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(4),
        Constraint::Length(6),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    let [week, hours] = Layout::horizontal([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(bottom);

    f.render_widget(Paragraph::new(Line::styled("Insights", bold(colors.primary))), title);
    let score = Paragraph::new("Score is % done, +10 per streak day, +20 for a Pomodoro today");
    f.render_widget(score.alignment(Alignment::Right), title);

    let (completed, total, _) = app.get_completion_stats();
    let cards_text = [
        ("Score", format!("{:.0}", app.get_productivity_score())),
        ("Focus today", count(app.get_focus_time_today(), "minute")),
        ("Done", format!("{completed} of {total}")),
        ("Streak", count(app.stats.current_streak, "day")),
    ];
    draw_cards(f, cards_text, colors, cards);

    let lines: Vec<Line> = app.get_suggestions().into_iter().map(Line::raw).collect();
    f.render_widget(Paragraph::new(lines).block(panel("Suggestions", colors.border)), suggestions);

    let trend = app.get_weekly_productivity_trend();
    let busiest = trend.iter().map(|(_, finished)| *finished).max().unwrap_or(0).max(1) as usize;
    let block = panel("Finished, last seven days", colors.border);
    let width = block.inner(week).width.saturating_sub(8) as usize;
    let lines: Vec<Line> = trend
        .iter()
        .map(|(day, finished)| {
            let mut line = Line::raw(format!("{day} "));
            line.spans.extend(bar(*finished as usize * width / busiest, width, colors.success));
            line.spans.push(Span::raw(format!("{finished:>4}")));
            line
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(block), week);

    let mut lines: Vec<Line> = app
        .get_peak_productivity_hours()
        .iter()
        .map(|(hour, finished)| Line::raw(format!("{hour:02}:00  {}", count(*finished, "task"))))
        .collect();
    if lines.is_empty() {
        lines.push(Line::raw("Finish a task to see this."));
    }
    f.render_widget(Paragraph::new(lines).block(panel("Busiest hours", colors.border)), hours);
    f.render_widget(Paragraph::new(key_hints(app, colors, keys.width)), keys);
}

fn draw_focus(f: &mut Frame, app: &App, colors: &ThemeColors, area: Rect) {
    let inner = popup(f, "Focus", (60, 5), colors.success, colors);
    let lines = match app.get_selected_task() {
        Some(task) => {
            let priority = format!("{:?}", task.priority).to_lowercase();
            vec![
                Line::styled(task.title.as_str(), bold(colors.primary)),
                Line::raw(""),
                Line::raw(format!("{} {}, {priority} priority", task.category.icon(), task.category.display_name())),
            ]
        }
        None => vec![Line::raw("No task is highlighted.")],
    };
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), inner);

    let keys = Rect { y: area.bottom().saturating_sub(1), height: area.height.min(1), ..area };
    f.render_widget(Paragraph::new(key_hints(app, colors, keys.width)), keys);
}
