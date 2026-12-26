//! The rows of a chart, written as a table's are, as numbers to draw: what each column is called, what
//! each cell stands for, and how far the scale goes. The one place they are read: a page, a reply, the
//! drawing and what is said aloud all go by it.
//!
//! ```text
//!   - chart: Day | Rain | Wind          names: Rain, Wind
//!     - row: Monday | 4 mm | 12         Monday: 4 and 12, shown as `4 mm` and `12`
//!   - chart: Rain by day                the title, over rows with one number each
//! ```

/// The most columns of numbers: more could not be told apart by a theme's colours.
pub const MOST_SERIES: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    /// Over it, where its line names no columns.
    pub title: Option<String>,
    /// What each column of numbers is called; none under a title.
    pub names: Vec<String>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub cells: Vec<Cell>,
}

/// One number: as it was written, and what it is; none for a cell with nothing in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub words: String,
    pub number: Option<f64>,
}

/// The cells of a table's line: what is between each `|`.
pub fn cells(line: &str) -> Vec<&str> {
    line.trim().trim_matches('|').split('|').map(str::trim).collect()
}

impl Chart {
    /// Read a chart's own words and its rows', or say what is wrong with the first that cannot be drawn.
    pub fn read<'a>(columns: &str, rows: impl IntoIterator<Item = &'a str>) -> Result<Chart, String> {
        let head = cells(columns);
        let texts: Vec<&str> = rows.into_iter().collect();
        let mut rows: Vec<Vec<&str>> = texts.iter().map(|row| cells(row)).collect();
        let across = if head.len() > 1 { head.len() } else { rows.first().map_or(0, Vec::len) };
        if across < 2 {
            return Err("a chart's row is a name and a number, with ` | ` between them: `Monday | 4`".to_string());
        }
        if across > MOST_SERIES + 1 {
            return Err(format!("a chart shows at most {MOST_SERIES} columns of numbers, and this has {}: leave some out, or use a table", across - 1));
        }
        // (`March | $900 |`: the last is not known, and a line's end is stripped with its cell.)
        for (row, _) in rows.iter_mut().zip(&texts).filter(|(_, text)| text.trim().ends_with('|')) {
            row.resize(row.len().max(across), "");
        }
        let mut read = Vec::new();
        for row in &rows {
            if row.len() != across {
                return Err(format!("the chart has {across} columns and the row `{}` has {} cells", row.join(" | "), row.len()));
            }
            let cell = |words: &&str| match number(words) {
                Ok(number) => Ok(Cell { words: words.to_string(), number }),
                Err(()) => Err(format!("`{words}` in the row of `{}` is not a number: after a row's name come numbers, such as `4`, `12.5 mm` or `$1,200`; one that is not known is left empty", row[0])),
            };
            read.push(Row { label: row[0].to_string(), cells: row[1..].iter().map(cell).collect::<Result<_, _>>()? });
        }
        if read.iter().flat_map(|row| &row.cells).all(|cell| cell.number.is_none()) {
            return Err("there is no number in it".to_string());
        }
        let (title, names) = match head.as_slice() {
            [title] => (Some(title.to_string()), Vec::new()),
            [_, names @ ..] => (None, names.iter().map(|name| name.to_string()).collect()),
            [] => (None, Vec::new()),
        };
        Ok(Chart { title, names, rows: read })
    }

    /// How many numbers each row has.
    pub fn across(&self) -> usize {
        self.rows.first().map_or(0, |row| row.cells.len())
    }

    /// The least and the most it shows, with nothing between them: from zero, as a bar's length says how much.
    pub fn from_zero(&self) -> (f64, f64) {
        let (least, most) = self.ends();
        (least.min(0.), most.max(0.))
    }

    fn ends(&self) -> (f64, f64) {
        let numbers = self.rows.iter().flat_map(|row| &row.cells).filter_map(|cell| cell.number);
        numbers.fold((f64::INFINITY, f64::NEG_INFINITY), |(least, most), number| (least.min(number), most.max(number)))
    }

    /// The numbers beside a line chart, from the least to the most, in steps a person counts in. From zero
    /// unless all of them lie far from it: then their changes would not be seen.
    pub fn steps(&self) -> Vec<f64> {
        const WANTED: f64 = 4.;
        let (least, most) = self.ends();
        let is_far = (least > 0. || most < 0.) && (most - least) < 0.5 * least.abs().min(most.abs());
        let (least, most) = if is_far && most > least { (least, most) } else { self.from_zero() };
        let span = if most > least { most - least } else { 1. };
        let rough = span / WANTED;
        let ten = 10f64.powf(rough.log10().floor());
        let step = [1., 2., 5., 10.].into_iter().map(|times| times * ten).find(|step| *step >= rough * 0.999).unwrap_or(10. * ten);
        let (first, last) = ((least / step).floor(), (most / step).ceil().max((least / step).floor() + 1.));
        (0..=(last - first).round() as usize).map(|at| (first + at as f64) * step).collect()
    }

    /// Each row in words, as a table is read aloud: `Monday: Rain 4 mm, Wind 12`.
    pub fn said(&self) -> Vec<String> {
        self.title.iter().cloned().chain(self.rows.iter().map(|row| said(&row.label, &self.names, row.cells.iter().map(|cell| cell.words.as_str())))).collect()
    }
}

/// One row of a table in words, with the name of each column where it has one; an empty cell says nothing.
pub fn said<'a>(label: &str, names: &[String], cells: impl Iterator<Item = &'a str>) -> String {
    let told = cells.enumerate().filter(|(_, words)| !words.is_empty()).map(|(at, words)| match names.get(at).filter(|name| !name.is_empty()) {
        Some(name) => format!("{name} {words}"),
        None => words.to_string(),
    });
    format!("{label}: {}", told.collect::<Vec<_>>().join(", "))
}

/// A step beside a line chart, in the fewest letters: `1200`, `0.5`, `3M`.
pub fn short(number: f64, step: f64) -> String {
    let (times, letter) = [(1e9, "B"), (1e6, "M"), (1e4, "k")].into_iter().find(|(least, _)| step.abs() >= *least / 10. && number.abs() >= *least).map_or((1., ""), |(least, letter)| (if letter == "k" { 1e3 } else { least }, letter));
    let (number, step) = (number / times, step / times);
    let places = if step >= 1. { 0 } else { (-step.log10().floor()) as usize };
    let words = format!("{number:.places$}");
    let words = if words.trim_start_matches('-').chars().all(|letter| ['0', '.'].contains(&letter)) { "0".to_string() } else { words };
    format!("{words}{letter}")
}

/// The number a cell says, whatever stands around it: `$1,200`, `12.5 mm`, `-3%`, `1.2k`. `None`: it says
/// nothing. `Err`: it has none, or more than one.
fn number(words: &str) -> Result<Option<f64>, ()> {
    let words = words.replace(['\u{2212}', '\u{2013}', '\u{2014}'], "-").replace(['\u{a0}', '\u{202f}', '_', '\''], "").replace("**", "");
    let words = words.trim();
    if matches!(words, "" | "-") {
        return Ok(None);
    }
    let first = words.find(|letter: char| letter.is_ascii_digit()).ok_or(())?;
    let first = if words[..first].ends_with('.') { first - 1 } else { first };
    let is_of_it = |letter: char| letter.is_ascii_digit() || ['.', ','].contains(&letter);
    let end = words[first..].find(|letter| !is_of_it(letter)).map_or(words.len(), |end| first + end);
    let (before, after) = (&words[..first], &words[end..]);
    if after.chars().any(|letter| letter.is_ascii_digit()) {
        return Err(());
    }
    let digits = words[first..end].trim_end_matches(['.', ',']);
    // `1,200` of `1,200.50`, and `1.200` of `1.200,50`, as it is written in many languages.
    let is_in_threes = |mark: char, decimals: char| {
        let (whole, rest) = digits.split_once(decimals).unwrap_or((digits, ""));
        whole.contains(mark) && !rest.contains([mark, decimals]) && whole.split(mark).skip(1).all(|part| part.len() == 3)
    };
    let plain = match digits.matches(',').count() {
        0 => digits.to_string(),
        _ if is_in_threes(',', '.') => digits.replace(',', ""),
        1 if is_in_threes('.', ',') => digits.replace('.', "").replace(',', "."),
        // (As it is written in many languages: `8,5`.)
        1 if !digits.contains('.') => digits.replace(',', "."),
        _ => return Err(()),
    };
    let times = match after.split_whitespace().next().filter(|_| !after.starts_with(' ')) {
        Some("k" | "K") => 1e3,
        Some("M") => 1e6,
        Some("B" | "bn") => 1e9,
        _ => 1.,
    };
    let number = plain.parse::<f64>().ok().map(|number| number * times).filter(|number| number.is_finite()).ok_or(())?;
// (`-$40`, and not the dash in `A-40`.)
    let is_below = before.rsplit_once('-').is_some_and(|(left, sign)| !left.ends_with(char::is_alphanumeric) && !sign.contains(|letter: char| letter.is_alphanumeric() || letter.is_whitespace()));
    Ok(Some(if is_below { -number } else { number }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_a_number_whatever_stands_around_it_or_is_refused() {
        let known = [("4", 4.), ("12.5 mm", 12.5), ("$1,200", 1200.), ("€1,234,567.50", 1234567.5), ("-3%", -3.), ("-$40", -40.), ("8,5 kg", 8.5), ("1.200,50 €", 1200.5), ("1.234.567,8", 1234567.8), ("1.2k", 1200.), ("3M", 3e6), ("5 m", 5.), ("\u{2212}2 °C", -2.), (".5", 0.5), ("**7**", 7.)];
        for (words, expected) in known {
            assert_eq!(number(words), Ok(Some(expected)), "{words}");
        }
        assert_eq!([number(""), number("-"), number("\u{2013}")], [Ok(None); 3]);
        for words in ["many", "2026-05-01", "1:30", "3 of 4", "1,2,3", "1.2.3"] {
            assert_eq!(number(words), Err(()), "{words}");
        }
        assert_eq!(number("A-4"), Ok(Some(4.)));
    }

    #[test]
    fn a_chart_is_read_as_a_table_is_and_says_what_is_wrong() {
        let chart = Chart::read("Day | Rain | Wind", ["Monday | 4 mm | 12", "Tuesday | | 9"]).unwrap();
        assert_eq!((chart.names.clone(), chart.across(), chart.title.clone()), (vec!["Rain".to_string(), "Wind".to_string()], 2, None));
        assert_eq!(chart.said(), ["Monday: Rain 4 mm, Wind 12", "Tuesday: Wind 9"]);
        let titled = Chart::read("Rain by day", ["Monday | 4"]).unwrap();
        assert_eq!((titled.title.as_deref(), titled.said()), (Some("Rain by day"), vec!["Rain by day".to_string(), "Monday: 4".to_string()]));
        let wrong = |columns: &str, rows: &[&str]| Chart::read(columns, rows.iter().copied()).unwrap_err();
        assert!(wrong("Rain", &["Monday"]).contains("a name and a number"));
        assert!(wrong("Day | Rain", &["Monday | 4 | 5"]).contains("2 columns and the row `Monday | 4 | 5` has 3"));
        assert!(wrong("Day | Rain", &["Monday | much"]).contains("`much` in the row of `Monday` is not a number"));
        assert!(wrong("a | b | c | d | e | f", &["1 | 2 | 3 | 4 | 5 | 6"]).contains("at most 4"));
        assert!(wrong("Day | Rain", &["Monday | "]).contains("a name and a number") || wrong("Day | Rain", &["Monday | -"]).contains("no number"));
    }

    #[test]
    fn the_scale_goes_in_steps_a_person_counts_in() {
        let steps = |numbers: &[&str]| {
            let rows: Vec<String> = numbers.iter().map(|number| format!("a | {number}")).collect();
            Chart::read("x", rows.iter().map(String::as_str)).unwrap().steps()
        };
        assert_eq!(steps(&["3", "7"]), [0., 2., 4., 6., 8.]);
        assert_eq!(steps(&["-3", "7"]), [-5., 0., 5., 10.]);
        // Far from zero, their changes are what there is to see.
        assert_eq!(steps(&["1002", "1007"]), [1002., 1004., 1006., 1008.]);
        assert_eq!(steps(&["0"]).first(), Some(&0.));
        assert_eq!(steps(&["5", "5"]).first(), Some(&0.));
        let written = |number, step| short(number, step);
        assert_eq!([written(0.5, 0.5), written(0., 0.2), written(1200., 200.), written(3e6, 1e6), written(20000., 5000.), written(-40., 20.)], ["0.5", "0", "1200", "3M", "20k", "-40"]);
    }
}
