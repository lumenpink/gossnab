//! Built-in terminal buffer editor and Divan recovery helpers for Gossnab.

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    execute,
    style::{Attribute, Color, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, IsTerminal, Stdout, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DivanRecoveryAction {
    Retry,
    Edit,
    Abort,
}

/// Parses keypress into Retry / Edit / Abort recovery decision.
pub fn parse_recovery_action(key: char) -> DivanRecoveryAction {
    match key {
        'r' | 'R' => DivanRecoveryAction::Retry,
        'e' | 'E' => DivanRecoveryAction::Edit,
        _ => DivanRecoveryAction::Abort,
    }
}

/// Prompts user interactively to Retry, Edit, or Abort when an API or forge call fails.
pub fn prompt_recovery_action(context_label: &str) -> DivanRecoveryAction {
    if !io::stdin().is_terminal() {
        return DivanRecoveryAction::Abort;
    }
    eprint!(
        "  Falha em {}. [r] Tentar novamente, [e] Editar texto, [q] Cancelar: ",
        context_label
    );
    let _ = io::stderr().flush();
    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_ok() {
        if let Some(ch) = input.trim().chars().next() {
            return parse_recovery_action(ch);
        }
    }
    DivanRecoveryAction::Abort
}

/// Formats initial prompt editor template preserving previous text on retry/edit.
pub fn format_divan_prompt_template(target_label: &str, previous_prompt: Option<&str>) -> String {
    let header = format!(
        "# Divan — Alvo: {}\n# Descreva a demanda, bug ou comentário abaixo (linhas com '#' ou '//' são ignoradas).\n# Ctrl+S / F2 salva e envia; Ctrl+Q / Esc cancela.\n\n",
        target_label
    );
    if let Some(prev) = previous_prompt {
        let trimmed = prev.trim();
        if !trimmed.is_empty() {
            return format!("{}{}\n", header, trimmed);
        }
    }
    header
}

/// Extracts clean prompt text filtering `#` and `//` instruction lines.
pub fn extract_prompt_from_buffer(content: &str) -> String {
    let filtered: Vec<&str> = content
        .lines()
        .filter(|line| {
            let t = line.trim();
            !t.starts_with('#') && !t.starts_with("//")
        })
        .collect();
    filtered.join("\n").trim().to_string()
}

/// Parses ticket buffer into (title, body), stripping leading `#` heading prefix on title if present.
pub fn parse_ticket_buffer(content: &str) -> Result<(String, String), String> {
    if content.trim().is_empty() {
        return Err("Conteúdo do ticket não pode ser vazio.".to_string());
    }

    let mut lines = content.lines();
    let mut raw_title = "";
    for line in lines.by_ref() {
        let t = line.trim();
        if !t.is_empty() && !t.starts_with("//") {
            raw_title = t;
            break;
        }
    }

    let title = raw_title.trim_start_matches('#').trim();
    if title.is_empty() {
        return Err("Título do ticket não pode ser vazio.".to_string());
    }

    let remaining: Vec<&str> = lines.filter(|l| !l.trim().starts_with("//")).collect();
    let body_lines = if let Some(first) = remaining.first() {
        if first.trim().is_empty() {
            &remaining[1..]
        } else {
            &remaining[..]
        }
    } else {
        &remaining[..]
    };

    let body = body_lines.join("\n").trim().to_string();
    Ok((title.to_string(), body))
}

pub struct Editor {
    pub title: String,
    lines: Vec<String>,
    cursor_row: usize,
    cursor_col: usize,
    scroll_offset: usize,
    status_message: String,
}

impl Editor {
    pub fn new(title: &str, initial_content: &str) -> Self {
        let lines: Vec<String> = if initial_content.is_empty() {
            vec![String::new()]
        } else {
            initial_content.lines().map(String::from).collect()
        };
        let lines = if lines.is_empty() {
            vec![String::new()]
        } else {
            lines
        };

        Self {
            title: title.to_string(),
            lines,
            cursor_row: 0,
            cursor_col: 0,
            scroll_offset: 0,
            status_message: "Ctrl+S / F2: Salvar   Ctrl+Q / Esc: Cancelar".to_string(),
        }
    }

    pub fn move_to_end(&mut self) {
        if let Some(last) = self.lines.last() {
            self.cursor_row = self.lines.len().saturating_sub(1);
            self.cursor_col = last.chars().count();
        }
    }

    pub fn to_content(&self) -> String {
        self.lines.join("\n")
    }

    pub fn insert_char(&mut self, c: char) {
        if self.cursor_row >= self.lines.len() {
            self.lines.push(String::new());
            self.cursor_row = self.lines.len() - 1;
        }
        let line = &mut self.lines[self.cursor_row];
        let byte_idx = char_to_byte_idx(line, self.cursor_col);
        line.insert(byte_idx, c);
        self.cursor_col += 1;
    }

    pub fn insert_newline(&mut self) {
        let line = &mut self.lines[self.cursor_row];
        let byte_idx = char_to_byte_idx(line, self.cursor_col);
        let right = line[byte_idx..].to_string();
        line.truncate(byte_idx);
        self.cursor_row += 1;
        self.lines.insert(self.cursor_row, right);
        self.cursor_col = 0;
    }

    pub fn delete_char_backward(&mut self) {
        if self.cursor_col > 0 {
            let line = &mut self.lines[self.cursor_row];
            let end_b = char_to_byte_idx(line, self.cursor_col);
            let start_b = char_to_byte_idx(line, self.cursor_col - 1);
            line.replace_range(start_b..end_b, "");
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            let current = self.lines.remove(self.cursor_row);
            self.cursor_row -= 1;
            let prev_len = self.lines[self.cursor_row].chars().count();
            self.lines[self.cursor_row].push_str(&current);
            self.cursor_col = prev_len;
        }
    }

    pub fn delete_char_forward(&mut self) {
        let len = self.lines[self.cursor_row].chars().count();
        if self.cursor_col < len {
            let line = &mut self.lines[self.cursor_row];
            let start_b = char_to_byte_idx(line, self.cursor_col);
            let end_b = char_to_byte_idx(line, self.cursor_col + 1);
            line.replace_range(start_b..end_b, "");
        } else if self.cursor_row + 1 < self.lines.len() {
            let next = self.lines.remove(self.cursor_row + 1);
            self.lines[self.cursor_row].push_str(&next);
        }
    }

    pub fn move_cursor(&mut self, key: KeyCode) {
        match key {
            KeyCode::Up => {
                if self.cursor_row > 0 {
                    self.cursor_row -= 1;
                    self.cursor_col = self
                        .cursor_col
                        .min(self.lines[self.cursor_row].chars().count());
                }
            }
            KeyCode::Down => {
                if self.cursor_row + 1 < self.lines.len() {
                    self.cursor_row += 1;
                    self.cursor_col = self
                        .cursor_col
                        .min(self.lines[self.cursor_row].chars().count());
                }
            }
            KeyCode::Left => {
                if self.cursor_col > 0 {
                    self.cursor_col -= 1;
                } else if self.cursor_row > 0 {
                    self.cursor_row -= 1;
                    self.cursor_col = self.lines[self.cursor_row].chars().count();
                }
            }
            KeyCode::Right => {
                let len = self.lines[self.cursor_row].chars().count();
                if self.cursor_col < len {
                    self.cursor_col += 1;
                } else if self.cursor_row + 1 < self.lines.len() {
                    self.cursor_row += 1;
                    self.cursor_col = 0;
                }
            }
            KeyCode::Home => self.cursor_col = 0,
            KeyCode::End => self.cursor_col = self.lines[self.cursor_row].chars().count(),
            _ => {}
        }
    }

    fn render(&mut self, stdout: &mut Stdout) -> io::Result<()> {
        let (cols, rows) = terminal::size().unwrap_or((80, 24));
        let cols = cols as usize;
        let visible_rows = (rows as usize).saturating_sub(2).max(1);

        if self.cursor_row < self.scroll_offset {
            self.scroll_offset = self.cursor_row;
        } else if self.cursor_row >= self.scroll_offset + visible_rows {
            self.scroll_offset = self.cursor_row - visible_rows + 1;
        }

        execute!(stdout, Hide, MoveTo(0, 0))?;
        execute!(
            stdout,
            SetBackgroundColor(Color::DarkBlue),
            SetForegroundColor(Color::White),
            SetAttribute(Attribute::Bold)
        )?;
        let header = format!(" GOSSNAB EDITOR — {}", self.title);
        let pad = cols.saturating_sub(header.chars().count());
        write!(stdout, "{}{}", header, " ".repeat(pad))?;
        execute!(stdout, ResetColor, Clear(ClearType::UntilNewLine))?;

        for row_idx in 0..visible_rows {
            execute!(stdout, MoveTo(0, (row_idx + 1) as u16))?;
            let line_idx = self.scroll_offset + row_idx;
            if let Some(line) = self.lines.get(line_idx) {
                let shown: String = line.chars().take(cols).collect();
                write!(stdout, "{}", shown)?;
            } else {
                execute!(stdout, SetForegroundColor(Color::DarkGrey))?;
                write!(stdout, "~")?;
                execute!(stdout, ResetColor)?;
            }
            execute!(stdout, Clear(ClearType::UntilNewLine))?;
        }

        execute!(
            stdout,
            MoveTo(0, (rows as usize).saturating_sub(1) as u16),
            SetBackgroundColor(Color::DarkGrey),
            SetForegroundColor(Color::White)
        )?;
        let status = format!(
            " {} | Ln {}, Col {}",
            self.status_message,
            self.cursor_row + 1,
            self.cursor_col + 1
        );
        let spad = cols.saturating_sub(status.chars().count());
        write!(stdout, "{}{}", status, " ".repeat(spad))?;
        execute!(
            stdout,
            ResetColor,
            MoveTo(
                self.cursor_col.min(cols.saturating_sub(1)) as u16,
                (self.cursor_row - self.scroll_offset + 1) as u16
            ),
            Show
        )?;
        stdout.flush()
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

pub fn run_editor(mut editor: Editor) -> Result<Option<String>, String> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Terminal interativo indisponível para abrir o editor.".to_string());
    }

    let mut stdout = io::stdout();
    terminal::enable_raw_mode().map_err(|e| format!("Falha ao ativar raw mode: {}", e))?;
    execute!(stdout, EnterAlternateScreen).map_err(|e| {
        let _ = terminal::disable_raw_mode();
        format!("Falha ao abrir alternate screen: {}", e)
    })?;

    let result = loop {
        if let Err(e) = editor.render(&mut stdout) {
            break Err(format!("Falha de renderização: {}", e));
        }

        match event::read() {
            Ok(Event::Key(KeyEvent {
                code, modifiers, ..
            })) => match (code, modifiers) {
                (KeyCode::Char('s'), KeyModifiers::CONTROL) | (KeyCode::F(2), _) => {
                    break Ok(Some(editor.to_content()));
                }
                (KeyCode::Char('q'), KeyModifiers::CONTROL) | (KeyCode::Esc, _) => {
                    break Ok(None);
                }
                (KeyCode::Enter, _) => editor.insert_newline(),
                (KeyCode::Backspace, _) => editor.delete_char_backward(),
                (KeyCode::Delete, _) => editor.delete_char_forward(),
                (
                    KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Home
                    | KeyCode::End,
                    _,
                ) => editor.move_cursor(code),
                (KeyCode::Char(c), m) if !m.contains(KeyModifiers::CONTROL) => {
                    editor.insert_char(c);
                }
                _ => {}
            },
            Ok(Event::Resize(_, _)) => {}
            Ok(_) => {}
            Err(e) => break Err(format!("Falha de leitura de teclado: {}", e)),
        }
    };

    let _ = execute!(stdout, Show, LeaveAlternateScreen);
    let _ = terminal::disable_raw_mode();
    result
}

pub fn edit_text(title: &str, initial_content: &str) -> Result<Option<String>, String> {
    let mut editor = Editor::new(title, initial_content);
    editor.move_to_end();
    run_editor(editor)
}

pub fn edit_prompt(target_label: &str, previous: Option<&str>) -> Result<Option<String>, String> {
    let initial = format_divan_prompt_template(target_label, previous);
    match edit_text(&format!("Divan ({})", target_label), &initial)? {
        Some(raw) => Ok(Some(extract_prompt_from_buffer(&raw))),
        None => Ok(None),
    }
}

/// Buffer inicial do editor de ticket (gossnab#95): criação abre
/// **vazio** — o molde antigo foi aposentado porque a higiene de
/// tickets é responsabilidade dos validadores do lunokhod#25, não de
/// quem cria. Retry/edição preserva o texto anterior, como antes.
pub fn ticket_initial_buffer(previous: Option<&str>) -> &str {
    previous.unwrap_or("")
}

pub fn edit_ticket(target_label: &str, previous: Option<&str>) -> Result<Option<String>, String> {
    let initial = ticket_initial_buffer(previous);
    edit_text(&format!("Ticket Direto ({})", target_label), initial)
}
