mod app;
mod models;
mod ui;
mod storage;
mod theme;
mod timer;

#[cfg(test)]
mod tests;

use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};

use ratatui::{backend::CrosstermBackend, Terminal};
use std::{io, time::Duration};

use crate::app::{App, CustomCategoryBuilder, InputMode};
use crate::storage::Storage;

fn main() -> Result<()> {
    // Read the tasks first, while an error still prints to a normal terminal.
    let app = App::new(Storage::new()?)?;

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_app(&mut terminal, app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res
}

fn run_app(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, mut app: App) -> Result<()> {
    loop {
        app.tick(chrono::Local::now());
        terminal.draw(|f| ui::draw(f, &app))?;

        if event::poll(Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char('c') {
                    app.should_quit = true;
                } else {
                    handle_key(&mut app, key.code);
                }
            }
        }

        if app.should_quit {
            // Status changes and deletes are not saved as they happen, so write everything on the way out.
            app.save()?;
            return Ok(());
        }
    }
}

fn handle_key(app: &mut App, key: KeyCode) {
    app.message = None;

    if app.should_show_welcome() {
        app.dismiss_welcome();
        return;
    }

    match app.input_mode {
        InputMode::Normal => match key {
            KeyCode::Char('q') => app.should_quit = true,
            KeyCode::Char('n') => {
                app.input_mode = InputMode::Insert;
                app.input_buffer.clear();
            }
            KeyCode::Char('d') => app.delete_selected_task(),
            KeyCode::Char('/') => {
                app.input_mode = InputMode::Search;
                app.search.clear();
                app.update_filtered_tasks();
            }
            KeyCode::Esc => {
                app.search.clear();
                app.update_filtered_tasks();
            }
            KeyCode::Char('s') => app.input_mode = InputMode::Statistics,
            KeyCode::Char('t') => app.cycle_theme(),
            KeyCode::Char(' ') => app.toggle_selected_task_status(),
            KeyCode::Char('e') => match app.export_data() {
                Ok(()) => app.say("Exported to termflow_export.json in this folder."),
                Err(e) => app.say(format!("Export failed: {}", e)),
            },
            KeyCode::Up | KeyCode::Char('k') => app.move_selection_up(),
            KeyCode::Down | KeyCode::Char('j') => app.move_selection_down(),
            KeyCode::Char('p') => app.start_pomodoro_for_selected_task(),
            KeyCode::Char('b') => {
                let break_type = if app.pomodoro_timer.should_start_long_break() {
                    crate::models::PomodoroType::LongBreak
                } else {
                    crate::models::PomodoroType::ShortBreak
                };
                app.start_break_session(break_type);
            }
            KeyCode::Char('T') => app.input_mode = InputMode::TimeBlocking,
            KeyCode::Char('w') => app.force_show_welcome(),
            KeyCode::Char('i') => app.input_mode = InputMode::Insights,
            KeyCode::Char('f') => app.input_mode = InputMode::FocusMode,
            _ => {}
        },
        InputMode::Statistics => match key {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('s') => {
                app.input_mode = InputMode::Normal;
            }
            _ => {}
        },
        InputMode::Insert => match key {
            KeyCode::Tab => {
                app.input_mode = InputMode::SelectCategory;
            }
            KeyCode::Esc => {
                app.input_mode = InputMode::Normal;
                app.input_buffer.clear();
            }
            KeyCode::Enter => {
                if !app.input_buffer.trim().is_empty()
                    && !app.check_duplicate_task(&app.input_buffer, &app.new_task_category)
                {
                    let task_title = std::mem::take(&mut app.input_buffer);
                    app.add_task(task_title);
                    app.input_mode = InputMode::Normal;
                }
            }
            KeyCode::Char(c) => {
                app.input_buffer.push(c);
            }
            KeyCode::Backspace => {
                app.input_buffer.pop();
            }
            _ => {}
        },
        InputMode::CreateCategory => match key {
            KeyCode::Esc => {
                app.input_mode = InputMode::SelectCategory;
                app.custom_category_step = 0;
                app.custom_category_data = CustomCategoryBuilder::default();
            }
            KeyCode::Tab => {
                match app.custom_category_step {
                    1 => app.cycle_emoji(),
                    2 => {
                        app.custom_category_data.color_index =
                            (app.custom_category_data.color_index + 1) % 7;
                    }
                    _ => {}
                }
            }
            KeyCode::Enter => {
                match app.custom_category_step {
                    0 => {
                        if !app.custom_category_data.name.trim().is_empty() {
                            app.custom_category_step = 1;
                        }
                    }
                    1 => {
                        app.custom_category_step = 2;
                    }
                    2 => {
                        app.complete_custom_category();
                    }
                    _ => {}
                }
            }
            KeyCode::Char(c) => {
                match app.custom_category_step {
                    0 => app.custom_category_data.name.push(c),
                    2 => {
                        if let '1'..='7' = c {
                            app.custom_category_data.color_index = c as u8 - b'1';
                        }
                    }
                    _ => {}
                }
            }
            KeyCode::Backspace if app.custom_category_step == 0 => {
                app.custom_category_data.name.pop();
            }
            _ => {}
        },
        InputMode::SelectCategory => match key {
            KeyCode::Tab => {
                app.cycle_category();
            }
            KeyCode::Enter => {
                let categories = app.get_all_categories();
                if app.category_selection == categories.len() {
                    app.input_mode = InputMode::CreateCategory;
                    app.custom_category_step = 0;
                } else {
                    app.input_mode = InputMode::Insert;
                }
            }
            KeyCode::Esc => {
                app.input_mode = InputMode::Insert;
            }
            _ => {}
        },
        InputMode::Search => match key {
            KeyCode::Esc => {
                app.input_mode = InputMode::Normal;
                app.search.clear();
                app.update_filtered_tasks();
            }
            KeyCode::Enter => {
                app.input_mode = InputMode::Normal;
            }
            KeyCode::Char(c) => {
                app.search.push(c);
                app.update_filtered_tasks();
            }
            KeyCode::Backspace => {
                app.search.pop();
                app.update_filtered_tasks();
            }
            _ => {}
        },
        InputMode::PomodoroTimer => match key {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('s') => app.stop_timer(),
            KeyCode::Char(' ') => app.pause_resume_timer(),
            _ => {}
        },
        InputMode::TimeBlocking => {
            let minutes = match key {
                KeyCode::Esc | KeyCode::Char('q') => None,
                KeyCode::Char('1') => Some(25),
                KeyCode::Char('2') => Some(45),
                KeyCode::Char('3') => Some(60),
                KeyCode::Char('4') => Some(90),
                _ => return,
            };
            app.input_mode = InputMode::Normal;
            if let Some(minutes) = minutes {
                app.add_time_block_to_selected(minutes);
            }
        }
        InputMode::Insights => match key {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.input_mode = InputMode::Normal;
            }
            _ => {}
        },
        InputMode::FocusMode => match key {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.input_mode = InputMode::Normal;
            }
            KeyCode::Char('p') => app.start_pomodoro_for_selected_task(),
            _ => {}
        },
    }
}
