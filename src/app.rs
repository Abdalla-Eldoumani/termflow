use crate::models::{Task, TaskStatus, Category, PomodoroType};
use crate::storage::{Storage, AppData, AppStats, AppConfig};
use crate::theme::Theme;
use crate::timer::{PomodoroTimer, TimerEvent};
use anyhow::Result;
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};
use uuid::Uuid;
use chrono::{DateTime, Duration, Local, NaiveDate, Timelike};

#[derive(Debug, Clone, PartialEq)]
pub enum InputMode {
    Normal,
    Insert,
    SelectCategory,
    CreateCategory,
    Search,
    Statistics,
    PomodoroTimer,
    TimeBlocking,
    Insights,
    FocusMode,
}

const NOTHING_HIGHLIGHTED: &str = "No task is highlighted. j and k move the highlight.";

#[derive(Debug)]
pub struct CustomCategoryBuilder {
    pub name: String,
    pub icon: String,
    pub color_index: u8,
    pub icon_selection: usize,
}

#[derive(Debug)]
pub struct App {
    pub tasks: HashMap<Uuid, Task>,
    /// The highlighted task. Every key that changes a task looks here, and so does the screen.
    pub selected_task: Option<Uuid>,
    /// The rows of the list, top to bottom.
    pub filtered_tasks: Vec<Uuid>,
    pub search: String,
    pub input_mode: InputMode,
    pub input_buffer: String,
    pub should_quit: bool,
    pub new_task_category: Category,
    pub category_selection: usize,
    pub custom_categories: Vec<Category>,
    pub custom_category_step: usize,
    pub custom_category_data: CustomCategoryBuilder,
    /// Stays under the list until the next key.
    pub message: Option<String>,
    pub stats: AppStats,
    pub config: AppConfig,
    pub storage: Storage,
    pub last_save: std::time::Instant,
    pub now: DateTime<Local>,
    
    pub pomodoro_timer: PomodoroTimer,
    pub timer_task_id: Option<Uuid>,
    pub show_welcome: bool,
}

impl Default for CustomCategoryBuilder {
    fn default() -> Self {
        Self {
            name: String::new(),
            icon: "📌".to_string(),
            color_index: 0,
            icon_selection: 0,
        }
    }
}

impl App {
    pub fn new(storage: Storage) -> Result<Self> {
        let app_data = storage.load()?;
        let show_welcome = app_data.tasks.is_empty();
        
        let mut app = Self {
            tasks: app_data.tasks,
            custom_categories: app_data.custom_categories,
            stats: app_data.stats,
            config: app_data.config,
            selected_task: None,
            filtered_tasks: Vec::new(),
            search: String::new(),
            input_mode: InputMode::Normal,
            input_buffer: String::new(),
            should_quit: false,
            new_task_category: Category::Personal,
            category_selection: 0,
            custom_category_step: 0,
            custom_category_data: CustomCategoryBuilder::default(),
            message: None,
            storage,
            last_save: std::time::Instant::now(),
            now: Local::now(),
            pomodoro_timer: PomodoroTimer::new(),
            timer_task_id: None,
            show_welcome,
        };
        
        app.update_filtered_tasks();
        app.update_streak();
        Ok(app)
    }

    /// Runs before every frame.
    pub fn tick(&mut self, now: DateTime<Local>) {
        self.now = now;
        self.update_streak();
        self.tick_timer();
    }

    pub fn save(&self) -> Result<()> {
        let data = AppData {
            tasks: self.tasks.clone(),
            custom_categories: self.custom_categories.clone(),
            stats: self.stats.clone(),
            config: self.config.clone(),
        };
        self.storage.save(&data)?;
        Ok(())
    }

    fn save_or_say(&mut self) {
        if let Err(error) = self.save() {
            self.say(format!("Couldn't save: {error}"));
        }
    }

    pub fn auto_save(&mut self) {
        if self.config.auto_save && self.last_save.elapsed().as_secs() > 5 {
            self.save_or_say();
            self.last_save = std::time::Instant::now();
        }
    }

    pub fn say(&mut self, message: impl Into<String>) {
        self.message = Some(message.into());
    }

    pub fn get_emoji_options() -> Vec<&'static str> {
        vec![
            "📌", "🎯", "🎨", "🎮", "🎸", "🏃", "🚀", "⭐",
            "💡", "📖", "✈️", "🏡", "🍕", "🎭", "🔧", "💻",
            "🎪", "🏖️", "🌱", "🎲", "🎬", "📸", "🎤", "🎧",
            "🏆", "🔥", "💎", "🌟", "🌈", "🦄", "🐉", "🦊",
        ]
    }

    pub fn cycle_emoji(&mut self) {
        let emojis = Self::get_emoji_options();
        self.custom_category_data.icon_selection = 
            (self.custom_category_data.icon_selection + 1) % emojis.len();
        self.custom_category_data.icon = emojis[self.custom_category_data.icon_selection].to_string();
    }

    pub fn complete_custom_category(&mut self) {
        let new_category = Category::Custom {
            name: self.custom_category_data.name.clone(),
            icon: self.custom_category_data.icon.clone(),
            color_index: self.custom_category_data.color_index,
        };
        
        self.custom_categories.push(new_category.clone());
        self.new_task_category = new_category;
        
        self.custom_category_data = CustomCategoryBuilder::default();
        self.custom_category_step = 0;
        self.input_mode = InputMode::Insert;
    }

    /// Counts back from today, or from yesterday while nothing is finished yet today.
    pub fn update_streak(&mut self) {
        let finished_on = |day: NaiveDate| self.stats.daily_completions.get(&day).is_some_and(|count| *count > 0);
        let today = self.now.date_naive();
        let start = if finished_on(today) { today } else { today - Duration::days(1) };
        let streak = start.iter_days().rev().take_while(|day| finished_on(*day)).count() as u32;
        
        self.stats.current_streak = streak;
        self.stats.longest_streak = self.stats.longest_streak.max(streak);
    }

    pub fn get_all_categories(&self) -> Vec<Category> {
        let mut categories = vec![
            Category::Personal,
            Category::Work,
            Category::Learning,
            Category::Health,
            Category::Finance,
        ];
        categories.extend(self.custom_categories.clone());
        categories
    }

    pub fn cycle_category(&mut self) {
        let categories = self.get_all_categories();
        self.category_selection = (self.category_selection + 1) % (categories.len() + 1);
        
        if self.category_selection < categories.len() {
            self.new_task_category = categories[self.category_selection].clone();
        }
    }

    pub fn check_duplicate_task(&self, title: &str, category: &Category) -> bool {
        self.tasks.values().any(|task| {
            task.title.to_lowercase() == title.to_lowercase() && 
            &task.category == category
        })
    }

    pub fn add_task(&mut self, title: String) {
        if self.check_duplicate_task(&title, &self.new_task_category) {
            return;
        }
        
        let task = Task::new(title, self.now)
            .with_category(self.new_task_category.clone());
        self.tasks.insert(task.id, task);
        self.search.clear();
        self.update_filtered_tasks();
        
        self.stats.total_tasks_created += 1;
        
        self.auto_save();
    }

    pub fn get_completion_stats(&self) -> (usize, usize, f32) {
        let total = self.tasks.len();
        let completed = self.tasks.values()
            .filter(|t| t.status == TaskStatus::Done)
            .count();
        let percentage = if total > 0 {
            (completed as f32 / total as f32) * 100.0
        } else {
            0.0
        };
        (completed, total, percentage)
    }

    pub fn cycle_theme(&mut self) {
        self.config.theme = match self.config.theme.as_str() {
            "cyberpunk" => "forest",
            "forest" => "ocean",
            "ocean" => "sunset",
            "sunset" => "midnight",
            "midnight" => "cyberpunk",
            _ => "cyberpunk",
        }.to_string();
        
        self.save_or_say();
    }
    
    pub fn get_theme_colors(&self) -> crate::theme::ThemeColors {
        let theme = match self.config.theme.as_str() {
            "cyberpunk" => Theme::Cyberpunk,
            "forest" => Theme::Forest,
            "ocean" => Theme::Ocean,
            "sunset" => Theme::Sunset,
            "midnight" => Theme::Midnight,
            _ => Theme::Cyberpunk,
        };
        theme.get_colors()
    }

    pub fn export_data(&self) -> Result<()> {
        let data = AppData {
            tasks: self.tasks.clone(),
            custom_categories: self.custom_categories.clone(),
            stats: self.stats.clone(),
            config: self.config.clone(),
        };
        
        self.storage.export_to_file("termflow_export.json", &data)
    }

    pub fn finished_today(&self) -> u32 {
        *self.stats.daily_completions.get(&self.now.date_naive()).unwrap_or(&0)
    }

    /// Rebuilds the rows from the search, in the order the list is drawn.
    pub fn update_filtered_tasks(&mut self) {
        let query = self.search.to_lowercase();
        let mut tasks: Vec<_> = self.tasks.values().filter(|task| task.matches(&query)).collect();
        tasks.sort_by_cached_key(|task| {
            (task.category.display_name(), task.category.clone(), Reverse(task.priority), task.created_at)
        });
        self.filtered_tasks = tasks.iter().map(|task| task.id).collect();
        
        let had_highlight = self.selected_task.is_some() || !query.is_empty();
        if had_highlight && self.selected_row().is_none() {
            self.selected_task = self.filtered_tasks.first().copied();
        }
    }

    pub fn selected_row(&self) -> Option<usize> {
        self.filtered_tasks.iter().position(|id| Some(*id) == self.selected_task)
    }

    pub fn delete_selected_task(&mut self) {
        let Some(row) = self.selected_row() else {
            self.say(NOTHING_HIGHLIGHTED);
            return;
        };
        let deleted = self.tasks.remove(&self.filtered_tasks[row]);
        self.update_filtered_tasks();
        // The next task moves up into the empty row, so the highlight stays where it was.
        self.selected_task = self.filtered_tasks.get(row).or(self.filtered_tasks.last()).copied();
        
        if let Some(task) = deleted {
            self.say(format!("Deleted {}.", task.title));
        }
    }
    
    pub fn get_selected_task(&self) -> Option<&Task> {
        self.selected_task.and_then(|id| self.tasks.get(&id))
    }
    
    pub fn toggle_selected_task_status(&mut self) {
        let Some(task) = self.selected_task.and_then(|id| self.tasks.get_mut(&id)) else {
            self.say(NOTHING_HIGHLIGHTED);
            return;
        };
        let last_change = task.updated_at.date_naive();
        task.status = match task.status {
            TaskStatus::Todo => TaskStatus::InProgress,
            TaskStatus::InProgress => TaskStatus::Done,
            TaskStatus::Done => TaskStatus::Todo,
        };
        task.updated_at = self.now;
        
        match task.status {
            TaskStatus::InProgress => {}
            TaskStatus::Done => {
                self.stats.total_tasks_completed += 1;
                *self.stats.daily_completions.entry(self.now.date_naive()).or_insert(0) += 1;
                self.say(format!("Done. {} finished today.", self.finished_today()));
            }
            // It was done until this key, so it comes off the day it was counted on.
            TaskStatus::Todo => {
                self.stats.total_tasks_completed = self.stats.total_tasks_completed.saturating_sub(1);
                if let Some(count) = self.stats.daily_completions.get_mut(&last_change) {
                    *count = count.saturating_sub(1);
                }
            }
        }
        self.update_streak();
    }
    
    pub fn move_selection_up(&mut self) {
        let row = self.selected_row().map_or(0, |row| row.saturating_sub(1));
        self.selected_task = self.filtered_tasks.get(row).copied();
    }
    
    pub fn move_selection_down(&mut self) {
        let row = self.selected_row().map_or(0, |row| (row + 1).min(self.filtered_tasks.len() - 1));
        self.selected_task = self.filtered_tasks.get(row).copied();
    }

    // Pomodoro Timer Methods
    pub fn start_pomodoro_for_selected_task(&mut self) {
        let Some(task) = self.selected_task.and_then(|id| self.tasks.get_mut(&id)) else {
            self.say(NOTHING_HIGHLIGHTED);
            return;
        };
        let minutes = self.pomodoro_timer.settings.work_duration_minutes;
        task.start_pomodoro(PomodoroType::Work, minutes, self.now);
        self.timer_task_id = Some(task.id);
        self.pomodoro_timer.start_session(PomodoroType::Work, self.timer_task_id);
        self.input_mode = InputMode::PomodoroTimer;
    }

    pub fn start_break_session(&mut self, break_type: PomodoroType) {
        self.pomodoro_timer.start_session(break_type, None);
        self.timer_task_id = None;
        self.input_mode = InputMode::PomodoroTimer;
    }

    pub fn pause_resume_timer(&mut self) {
        if self.pomodoro_timer.is_paused {
            self.pomodoro_timer.resume();
        } else {
            self.pomodoro_timer.pause();
        }
    }

    pub fn stop_timer(&mut self) {
        self.pomodoro_timer.stop();
        self.timer_task_id = None;
        self.input_mode = InputMode::Normal;
        self.say("Timer stopped.");
    }

    pub fn tick_timer(&mut self) {
        match self.pomodoro_timer.tick() {
            TimerEvent::WorkSessionCompleted => {
                let mut minutes = 0;
                if let Some(task) = self.timer_task_id.and_then(|id| self.tasks.get_mut(&id)) {
                    task.complete_pomodoro();
                    minutes = task.get_total_pomodoro_time();
                }
                let length = if self.pomodoro_timer.should_start_long_break() { "long" } else { "short" };
                self.say(format!("Pomodoro saved, {minutes} minutes on this task. Press b for a {length} break."));
                self.input_mode = InputMode::Normal;
                self.save_or_say();
            }
            TimerEvent::BreakCompleted | TimerEvent::LongBreakCompleted => {
                self.say("The break is over. Press p to start the next Pomodoro.");
                self.input_mode = InputMode::Normal;
            }
            _ => {}
        }
    }

    pub fn get_pomodoro_stats(&self) -> (u32, u32, u32) {
        let total_sessions = self.tasks.values()
            .flat_map(|task| &task.pomodoro_sessions)
            .filter(|session| session.completed && session.session_type == PomodoroType::Work)
            .count() as u32;
        let total_focus_time: u32 = self.tasks.values()
            .map(|task| task.get_total_pomodoro_time())
            .sum();
        let today_sessions = self.get_today_pomodoro_sessions();
        
        (total_sessions, total_focus_time, today_sessions)
    }

    pub fn get_today_pomodoro_sessions(&self) -> u32 {
        let today = self.now.date_naive();
        self.tasks.values()
            .flat_map(|task| &task.pomodoro_sessions)
            .filter(|session| {
                session.completed && 
                session.start_time.date_naive() == today &&
                session.session_type == PomodoroType::Work
            })
            .count() as u32
    }

    pub fn add_time_block_to_selected(&mut self, duration_minutes: u32) {
        let start_time = self.now + Duration::minutes(5);
        if let Some(task) = self.selected_task.and_then(|id| self.tasks.get_mut(&id)) {
            task.add_time_block(start_time, duration_minutes);
            self.say(format!("Blocked out {} minutes from {}.", duration_minutes, start_time.format("%H:%M")));
        } else {
            self.say(NOTHING_HIGHLIGHTED);
        }
    }

    /// The next five blocks: start, minutes, task title.
    pub fn get_upcoming_time_blocks(&self) -> Vec<(DateTime<Local>, u32, &str)> {
        let mut blocks: Vec<_> = self.tasks.values()
            .flat_map(|task| task.time_blocks.iter().map(move |block| (block.start_time, block.duration_minutes, task.title.as_str())))
            .filter(|(start_time, ..)| *start_time > self.now)
            .collect();
        blocks.sort();
        blocks.truncate(5);
        blocks
    }

    pub fn dismiss_welcome(&mut self) {
        self.show_welcome = false;
    }

    pub fn should_show_welcome(&self) -> bool {
        self.show_welcome
    }

    pub fn force_show_welcome(&mut self) {
        self.show_welcome = true;
    }

    /// Fixed rules: how much is done, Pomodoro minutes, how many categories, the hour.
    pub fn get_suggestions(&self) -> Vec<String> {
        let (_, total, percentage) = self.get_completion_stats();
        if total == 0 {
            return vec!["Nothing to go on yet. Add a task with n.".to_string()];
        }
        let mut suggestions = Vec::new();
        
        if percentage < 30.0 {
            suggestions.push("Less than a third of the list is done. Splitting the biggest task can help.".to_string());
        } else if percentage > 80.0 {
            suggestions.push("More than 80% of the list is done. Add what comes next.".to_string());
        }
        
        let (_, focus_minutes, _) = self.get_pomodoro_stats();
        if focus_minutes == 0 {
            suggestions.push("No Pomodoros yet. Press p on a task to start one.".to_string());
        } else if focus_minutes > 300 {
            suggestions.push(format!("These tasks have had {} hours of Pomodoros so far.", focus_minutes / 60));
        }
        
        let categories: BTreeSet<_> = self.tasks.values().map(|task| &task.category).collect();
        if categories.len() == 1 {
            suggestions.push("Every task is in one category. Tab picks another while you add one.".to_string());
        }
        
        match self.now.hour() {
            6..=9 => suggestions.push("It's early, so do the hardest task first.".to_string()),
            14..=16 => suggestions.push("One short Pomodoro gets you through the middle of the afternoon.".to_string()),
            20..=23 => suggestions.push("It's late. Pick the first task for tomorrow before you quit.".to_string()),
            _ => {}
        }
        
        if suggestions.is_empty() {
            suggestions.push("Nothing to suggest right now.".to_string());
        }
        suggestions
    }

    pub fn get_productivity_score(&self) -> f32 {
        if self.tasks.is_empty() {
            return 0.0;
        }

        let completion_rate = self.tasks.values()
            .filter(|t| t.status == TaskStatus::Done)
            .count() as f32 / self.tasks.len() as f32;

        let streak_bonus = (self.stats.current_streak as f32 * 0.1).min(0.5);
        let pomodoro_bonus = if self.get_today_pomodoro_sessions() > 0 { 0.2 } else { 0.0 };

        ((completion_rate + streak_bonus + pomodoro_bonus) * 100.0).min(100.0)
    }

    pub fn get_focus_time_today(&self) -> u32 {
        let today = self.now.date_naive();
        self.tasks.values()
            .flat_map(|task| &task.pomodoro_sessions)
            .filter(|session| {
                session.completed && 
                session.start_time.date_naive() == today &&
                session.session_type == PomodoroType::Work
            })
            .map(|session| session.duration_minutes)
            .sum()
    }

    pub fn get_weekly_productivity_trend(&self) -> Vec<(String, u32)> {
        let mut weekly_data = Vec::new();
        let today = self.now.date_naive();
        
        for i in 0..7 {
            let date = today - Duration::days(i);
            let day_name = date.format("%a").to_string();
            let completed_tasks = self.stats.daily_completions.get(&date).unwrap_or(&0);
            weekly_data.push((day_name, *completed_tasks));
        }
        
        weekly_data.reverse();
        weekly_data
    }

    pub fn get_peak_productivity_hours(&self) -> Vec<(u32, u32)> {
        let mut hour_counts = HashMap::new();
        
        for task in self.tasks.values() {
            if task.status == TaskStatus::Done {
                let hour = task.updated_at.hour();
                *hour_counts.entry(hour).or_insert(0) += 1;
            }
        }
        
        let mut sorted_hours: Vec<_> = hour_counts.into_iter().collect();
        sorted_hours.sort_by_key(|(hour, count)| (Reverse(*count), *hour));
        sorted_hours.truncate(5);
        sorted_hours
    }
}