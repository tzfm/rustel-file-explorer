//! Standalone interactive demo of `rustel-file-explorer`.
//!
//! Run with:
//! ```sh
//! cargo run --example demo -- [starting-directory]
//! ```

use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use rustel_file_explorer::{
    EntryFilter, ExplorerConfig, ExplorerInput, ExplorerMode, ExplorerMouseEvent, ExplorerOutcome,
    ExplorerState, FilterPolicy, render,
};

fn main() -> io::Result<()> {
    let start_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let mut cfg = ExplorerConfig::new("Open File", "Open", ExplorerMode::OpenFile, start_dir);
    cfg.filter = EntryFilter {
        policy: FilterPolicy::Dim,
        locked: false,
        allow_non_matching_confirm: true,
        ..EntryFilter::default()
    };
    cfg.hint = Some(
        "Double-click folder enters · / filter · Ctrl+L path · Drag preview to select · ? keys · Esc closes"
            .into(),
    );

    let mut state = ExplorerState::open(cfg);
    let started = Instant::now();

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run_loop(&mut terminal, &mut state, started);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture,
        DisableBracketedPaste
    )?;
    terminal.show_cursor()?;

    match result? {
        Some(paths) => {
            for p in paths {
                println!("{}", p.display());
            }
        }
        None => eprintln!("Cancelled."),
    }
    Ok(())
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    state: &mut ExplorerState,
    started: Instant,
) -> io::Result<Option<Vec<PathBuf>>> {
    loop {
        state.poll();
        let mut frame_area = ratatui::layout::Rect::default();
        terminal.draw(|frame| {
            frame_area = frame.area();
            let (_modal, cursor) = render(state, frame_area, frame.buffer_mut());
            if let Some((cx, cy)) = cursor {
                frame.set_cursor_position((cx, cy));
            }
        })?;

        if !event::poll(Duration::from_millis(33))? {
            continue;
        }
        let now_ms = started.elapsed().as_millis() as u64;
        let outcome = match event::read()? {
            Event::Key(key) => state.handle_input(ExplorerInput::Key(key), frame_area, now_ms),
            Event::Mouse(mouse) => state.handle_input(
                ExplorerInput::Mouse(ExplorerMouseEvent::from(mouse)),
                frame_area,
                now_ms,
            ),
            Event::Paste(text) => {
                state.handle_input(ExplorerInput::Paste(text), frame_area, now_ms)
            }
            Event::Resize(_, _) => ExplorerOutcome::Dirty,
            _ => ExplorerOutcome::None,
        };
        match outcome {
            ExplorerOutcome::Confirmed(paths) => return Ok(Some(paths)),
            ExplorerOutcome::ConfirmedSubItem { item_path, .. } => {
                return Ok(Some(vec![item_path]));
            }
            ExplorerOutcome::ConfirmedRaw(raw) => return Ok(Some(vec![PathBuf::from(raw)])),
            ExplorerOutcome::Dismissed => return Ok(None),
            _ => {}
        }
    }
}
