# TermFlow

A to-do list and Pomodoro timer for people who already have a terminal open all day. Everything is on the keyboard, and it's written in Rust with [ratatui](https://github.com/ratatui/ratatui).

![TermFlow with seven tasks in three categories](images/image.png)

## Run it

You need Rust 1.85 or newer.

```bash
git clone https://github.com/Abdalla-Eldoumani/termflow.git
cd termflow
cargo run --release
```

The first time, it opens on a page with every key. `w` brings that page back.

## What it does

A task goes from to do, to in progress, to done, and `Space` moves the highlighted one along. The list is grouped by category. There are five to start with and you can add your own, with an icon and a colour. `/` filters the list while you type.

`p` starts a 25 minute Pomodoro on the highlighted task, and when it finishes the minutes are saved on that task. Breaks are 5 minutes, or 15 after every fourth Pomodoro since you opened it. `T` blocks out 25, 45, 60 or 90 minutes for a task, starting five minutes from now.

`s` shows your streak, your tasks by category, and what you finished on each day of the last five weeks.

`i` shows a score, your last seven days, the hours you finish the most in, and a few suggestions. The suggestions are fixed rules about how much of the list is done, your Pomodoro minutes, how many categories you use and the time of day. The score is the percentage of tasks done, plus 10 for each day of your streak up to 50, plus 20 if you finished a Pomodoro today. It stops at 100.

## Keys

| Key | Action |
|-----|--------|
| `j` / `k` or the arrows | Move the highlight |
| `n` | New task (`Tab` picks a category, `Enter` saves) |
| `Space` | To do, in progress, done |
| `d` | Delete the task |
| `/` | Search (`Enter` keeps the filter, `Esc` clears it) |
| `p` | Start a Pomodoro on the task |
| `b` | Take a break |
| `T` | Block out time for the task |
| `f` | Show only the task |
| `s` | Statistics |
| `i` | Insights |
| `t` | Next colour theme, out of five |
| `e` | Export to `termflow_export.json` in the current folder |
| `w` | All the keys |
| `q` or `Ctrl-C` | Save and quit |

While the timer runs, `Space` pauses it, and `s` or `Esc` stops it. Everywhere else `Esc` takes you back to the list.

To add a category, press `Tab` until you reach "New category" and press `Enter`. Type its name, then use `Tab` to go through the icons and the colours, with `Enter` after each.

## Your data

Everything is in one JSON file, `termflow_data.json`. On Linux it's in `~/.local/share/termflow/`, and on Windows it's in `%APPDATA%\termflow\TermFlow\data\`.

It's written when you add a task (at most once every five seconds), when a Pomodoro finishes, when you change the theme, and when you quit. Each save first copies the last one to `termflow_data.bak`. If the file is ever damaged, TermFlow tells you and stops before it writes anything over it.

## How it works

The timer in `src/timer.rs` doesn't count down. It remembers when the session started and works out what's left from the clock, so a slow screen can't make it drift. When you resume after a pause, it moves the start time forward by as long as the pause was.

The rows are put in order in one place, `update_filtered_tasks` in `src/app.rs`, and the screen draws them as they come. The highlight remembers the task itself, so it stays on it when you add, search or delete.

The five main screens are in [`screens/`](screens) as text, each at 80x24 and 120x30. A test draws the app into memory and compares it with those files, so a layout change shows up in the diff. After one you meant to make, run `UPDATE_SCREENS=1 cargo test` and commit the files.

## What it doesn't do yet

- Nothing rings or pops up when a Pomodoro ends. You have to look.
- You can't set a priority, a description or a due date from the app. Every task is medium priority.
- If you close the terminal window without quitting, you lose what changed since the last save.

## License

MIT. See [LICENSE](LICENSE).
