//! AutoSched text files and their value formats.
//!
//! Every input file is a tab-separated sheet whose first line names the
//! columns. Files are UTF-16 with a byte-order mark (as AutoSched writes them)
//! or UTF-8. Numbers are read as exact decimals and converted to integer
//! milliseconds or parts per million, so no floating-point rounding enters the
//! model data.

use std::fmt::Display;
use std::str::FromStr;

use des_engine::SimTime;

use super::{Distribution, Probability};
use crate::error::{Error, Result};

/// Decodes a text file: UTF-16 when it starts with a byte-order mark, UTF-8 otherwise.
pub(crate) fn decode(file: &str, bytes: &[u8]) -> Result<String> {
    let invalid = || Error::new(format!("{file}: invalid text encoding"));
    let utf16 = |body: &[u8], from_bytes: fn([u8; 2]) -> u16| {
        if !body.len().is_multiple_of(2) {
            return Err(invalid());
        }
        let units = body.as_chunks::<2>().0.iter().map(|pair| from_bytes([pair[0], pair[1]]));
        char::decode_utf16(units).collect::<Result<String, _>>().map_err(|_| invalid())
    };
    match bytes {
        [0xFF, 0xFE, body @ ..] => utf16(body, u16::from_le_bytes),
        [0xFE, 0xFF, body @ ..] => utf16(body, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, body @ ..] => String::from_utf8(body.to_vec()).map_err(|_| invalid()),
        body => String::from_utf8(body.to_vec()).map_err(|_| invalid()),
    }
}

/// A tab-separated file with a header line.
pub(crate) struct Sheet {
    file: String,
    columns: Vec<String>,
    text: String,
}

impl Sheet {
    pub fn parse(file: &str, bytes: &[u8]) -> Result<Sheet> {
        let text = decode(file, bytes)?;
        let header = text.lines().next().ok_or_else(|| Error::new(format!("{file}: empty file")))?;
        let columns = header.split('\t').map(|column| column.trim().to_owned()).collect();
        Ok(Sheet { file: file.to_owned(), columns, text })
    }

    /// Records in file order; blank lines are skipped.
    pub fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        self.text.lines().enumerate().skip(1).filter(|(_, line)| !line.trim().is_empty()).map(|(index, line)| Row {
            sheet: self,
            line: index + 1,
            cells: line.split('\t').collect(),
        })
    }
}

/// One record of a sheet. Accessors name the column and report errors with
/// the file name and line number.
pub(crate) struct Row<'a> {
    sheet: &'a Sheet,
    line: usize,
    cells: Vec<&'a str>,
}

impl<'a> Row<'a> {
    /// Trimmed cell of `column`; empty when the cell or the whole column is absent.
    pub fn text(&self, column: &str) -> &'a str {
        self.sheet
            .columns
            .iter()
            .position(|name| name == column)
            .and_then(|index| self.cells.get(index))
            .map_or("", |cell| cell.trim())
    }

    pub fn optional(&self, column: &str) -> Option<&'a str> {
        Some(self.text(column)).filter(|text| !text.is_empty())
    }

    pub fn required(&self, column: &str) -> Result<&'a str> {
        self.optional(column).ok_or_else(|| self.error(format!("{column} is empty")))
    }

    pub fn number<T: FromStr>(&self, column: &str) -> Result<T> {
        let text = self.required(column)?;
        text.parse().map_err(|_| self.error(format!("{column} = {text:?} is not a valid number")))
    }

    /// `yes` or `no`; an empty cell means `no`.
    pub fn flag(&self, column: &str) -> Result<bool> {
        match self.text(column) {
            "yes" => Ok(true),
            "no" | "" => Ok(false),
            other => Err(self.error(format!("{column} = {other:?} is neither yes nor no"))),
        }
    }

    /// Duration in `column`, measured in the unit named in `units_column`.
    pub fn duration(&self, column: &str, units_column: &str) -> Result<SimTime> {
        self.time(column, self.required(units_column)?)
    }

    /// Duration in `column`, measured in `unit` (see [`time_unit`]).
    pub fn time(&self, column: &str, unit: &str) -> Result<SimTime> {
        let unit = time_unit(unit).ok_or_else(|| self.error(format!("unknown time unit {unit:?}")))?;
        let value = self.decimal(column)?;
        if value.is_negative() {
            return Err(self.error(format!("{column} must not be negative")));
        }
        value
            .scaled(unit.as_milliseconds())
            .map(SimTime::from_milliseconds)
            .ok_or_else(|| self.error(format!("{column} is out of range")))
    }

    /// A percentage, read exactly as a probability.
    pub fn percent(&self, column: &str) -> Result<Probability> {
        let value = self.decimal(column)?;
        value
            .scaled(Probability::ONE.parts_per_million() as i64 / 100)
            .and_then(|ppm| u32::try_from(ppm).ok())
            .filter(|&ppm| ppm <= Probability::ONE.parts_per_million())
            .map(Probability::from_parts_per_million)
            .ok_or_else(|| self.error(format!("{column} is not a percentage between 0 and 100")))
    }

    /// Calendar date `MM/DD/YY HH:MM:SS` as milliseconds since 1970-01-01.
    pub fn date(&self, column: &str) -> Result<i64> {
        let text = self.required(column)?;
        parse_date(text).ok_or_else(|| self.error(format!("{column} = {text:?} is not a date")))
    }

    /// The milliseconds of the duration in `column`, as the input tables hold them.
    pub fn millis(&self, column: &str, units_column: &str) -> Result<i64> {
        self.duration(column, units_column).map(SimTime::as_milliseconds)
    }

    /// Random variable given by a distribution name and up to two parameters
    /// in a common time unit. An empty distribution name means `constant`.
    pub fn distribution(&self, kind: &str, first: &str, second: &str, units: &str) -> Result<Distribution> {
        let mean = self.duration(first, units)?;
        match self.text(kind) {
            "" | "constant" => Ok(Distribution::Constant(mean)),
            "exponential" => Ok(Distribution::Exponential { mean }),
            "uniform" => {
                let half_width = self.duration(second, units)?;
                if half_width > mean {
                    return Err(self.error(format!("{second} exceeds {first}: negative durations")));
                }
                Ok(Distribution::Uniform { mean, half_width })
            }
            other => Err(self.error(format!("{kind} = {other:?} is not supported"))),
        }
    }

    pub fn error(&self, message: impl Display) -> Error {
        Error::new(format!("{}:{}: {message}", self.sheet.file, self.line))
    }

    fn decimal(&self, column: &str) -> Result<Decimal> {
        let text = self.required(column)?;
        Decimal::parse(text).ok_or_else(|| self.error(format!("{column} = {text:?} is not a number")))
    }
}

/// A decimal number held exactly as `digits / 10^scale`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Decimal {
    digits: i128,
    scale: u32,
}

impl Decimal {
    fn parse(text: &str) -> Option<Decimal> {
        let (negative, body) = match text.strip_prefix('-') {
            Some(body) => (true, body),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
        let digits = whole.bytes().chain(fraction.bytes());
        if whole.len() + fraction.len() == 0 || whole.len() + fraction.len() > 30 {
            return None;
        }
        let mut value: i128 = 0;
        for digit in digits {
            if !digit.is_ascii_digit() {
                return None;
            }
            value = value * 10 + i128::from(digit - b'0');
        }
        Some(Decimal { digits: if negative { -value } else { value }, scale: fraction.len() as u32 })
    }

    fn is_negative(self) -> bool {
        self.digits < 0
    }

    /// `self × factor`, rounded half away from zero to an integer.
    fn scaled(self, factor: i64) -> Option<i64> {
        let divisor = 10_i128.pow(self.scale);
        let product = self.digits.checked_mul(i128::from(factor))?;
        let rounded = (product.abs() + divisor / 2) / divisor;
        i64::try_from(rounded * product.signum()).ok()
    }
}

/// The length of a time unit of the SMT2020 data: `sec`, `min`, `hr` or `day`.
pub(crate) fn time_unit(name: &str) -> Option<SimTime> {
    match name {
        "sec" => Some(SimTime::from_seconds(1)),
        "min" => Some(SimTime::from_minutes(1)),
        "hr" => Some(SimTime::from_hours(1)),
        "day" => Some(SimTime::from_days(1)),
        _ => None,
    }
}

/// Parses `MM/DD/YY HH:MM:SS` (or a four-digit year) into milliseconds since
/// 1970-01-01. Two-digit years are years of the 2000s, as in all SMT2020 files.
pub(crate) fn parse_date(text: &str) -> Option<i64> {
    let (date, time) = text.split_once(' ').unwrap_or((text, "00:00:00"));
    let fields = |text: &str, separator: char| -> Option<[i64; 3]> {
        let mut parts = text.trim().split(separator).map(|part| part.parse::<i64>().ok());
        let fields = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(fields)
    };
    let [month, day, year] = fields(date, '/')?;
    let [hour, minute, second] = fields(time, ':')?;
    let year = if year < 100 { 2000 + year } else { year };
    let valid = (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day)
        && (0..24).contains(&hour)
        && (0..60).contains(&minute)
        && (0..60).contains(&second);
    valid.then(|| {
        days_from_civil(year, month, day) * SimTime::from_days(1).as_milliseconds()
            + ((hour * 60 + minute) * 60 + second) * SimTime::from_seconds(1).as_milliseconds()
    })
}

/// Formats milliseconds since 1970-01-01 as `MM/DD/YYYY HH:MM:SS`, dropping
/// fractions of a second.
pub(crate) fn format_date(millis: i64) -> String {
    let (days, millis) = (millis.div_euclid(SimTime::from_days(1).as_milliseconds()), millis.rem_euclid(SimTime::from_days(1).as_milliseconds()));
    let (year, month, day) = civil_from_days(days);
    let seconds = millis / SimTime::from_seconds(1).as_milliseconds();
    format!("{month:02}/{day:02}/{year:04} {:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

fn days_in_month(year: i64, month: i64) -> i64 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The proleptic Gregorian date (year, month, day) of a day since 1970-01-01,
/// the inverse of [`days_from_civil`] (H. Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_convert_exactly() {
        let minutes = |text: &str| Decimal::parse(text).unwrap().scaled(60_000).unwrap();
        assert_eq!(minutes("27397.61"), 1_643_856_600);
        assert_eq!(minutes("0.1338"), 8_028);
        assert_eq!(minutes("7.5"), 450_000);
        assert_eq!(minutes(".5"), 30_000);
        assert_eq!(Decimal::parse("1.7").unwrap().scaled(10_000), Some(17_000));
        assert_eq!(Decimal::parse("0.00001").unwrap().scaled(60_000), Some(1));
        assert!(Decimal::parse("1e3").is_none());
        assert!(Decimal::parse("").is_none());
        assert!(Decimal::parse(".").is_none());
    }

    #[test]
    fn dates_count_from_the_unix_epoch() {
        assert_eq!(parse_date("01/01/1970 00:00:00"), Some(0));
        assert_eq!(parse_date("01/01/70"), parse_date("01/01/2070 00:00:00"));
        let start = parse_date("01/01/18 00:00:00").unwrap();
        assert_eq!(start, 17_532 * SimTime::from_days(1).as_milliseconds());
        let leap = parse_date("03/01/20 00:00:00").unwrap() - parse_date("02/28/20 00:00:00").unwrap();
        assert_eq!(leap, 2 * SimTime::from_days(1).as_milliseconds());
        assert_eq!(parse_date("06/21/18 05:38:29").unwrap() - start, (171 * 86_400 + 5 * 3_600 + 38 * 60 + 29) * 1_000);
        assert!(parse_date("02/30/18 00:00:00").is_none());
    }

    #[test]
    fn dates_format_as_they_parse() {
        for text in ["01/01/1970 00:00:00", "02/29/2020 23:59:59", "01/01/2018 08:00:00", "12/31/1969 12:30:05"] {
            assert_eq!(format_date(parse_date(text).unwrap()), text);
        }
        assert_eq!(format_date(parse_date("06/21/18 05:38:29").unwrap() + 999), "06/21/2018 05:38:29");
    }

    #[test]
    fn utf16_files_are_decoded() {
        let bytes: Vec<u8> =
            [0xFF, 0xFE].into_iter().chain("A\tB\r\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(decode("x", &bytes).unwrap(), "A\tB\r\n");
    }
}
