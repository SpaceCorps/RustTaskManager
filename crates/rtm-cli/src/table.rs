//! Text tables.

use std::fmt;

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Right,
}

pub struct Table {
    aligns: Vec<Align>,
    /// The first row is the header.
    rows: Vec<Vec<String>>,
}

impl Table {
    pub fn new(columns: &[(&str, Align)]) -> Self {
        Self {
            aligns: columns.iter().map(|column| column.1).collect(),
            rows: vec![columns.iter().map(|column| column.0.into()).collect()],
        }
    }

    pub fn row<const N: usize>(&mut self, cells: [String; N]) {
        debug_assert_eq!(N, self.aligns.len());
        self.rows
            .push(cells.iter().map(|cell| clean(cell)).collect());
    }

    pub fn without_header(&self) -> String {
        let text = self.to_string();
        text.split_once('\n')
            .map_or(String::new(), |(_, rest)| rest.into())
    }
}

impl fmt::Display for Table {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let widths: Vec<usize> = (0..self.aligns.len())
            .map(|column| {
                let lengths = self.rows.iter().map(|row| row[column].chars().count());
                lengths.max().unwrap_or(0)
            })
            .collect();
        for row in &self.rows {
            let mut line = String::new();
            for ((cell, &width), align) in row.iter().zip(&widths).zip(&self.aligns) {
                let padded = match align {
                    Align::Left => format!("{cell:<width$}"),
                    Align::Right => format!("{cell:>width$}"),
                };
                line.push_str(&padded);
                line.push_str("  ");
            }
            writeln!(f, "{}", line.trim_end())?;
        }
        Ok(())
    }
}

/// A process chooses its own name, so it could hold codes that control the
/// terminal.
pub fn clean(text: &str) -> String {
    text.replace(char::is_control, "\u{fffd}")
}

/// A value, or a dash when the system does not tell it.
pub fn cell<T>(value: Option<T>, format: impl Fn(T) -> String) -> String {
    value.map_or_else(|| "-".into(), format)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_line_up() {
        let mut table = Table::new(&[("A", Align::Right), ("NAME", Align::Left)]);
        table.row(["100".into(), "é\u{1b}[2J".into()]);
        table.row(["2".into(), String::new()]);
        assert_eq!(table.to_string(), "  A  NAME\n100  é\u{fffd}[2J\n  2\n");
    }
}
