//! 生日页的日期计算：出生天数、周岁、以及下一个生日的倒计时。
//!
//! 生日保存在 `settings.txt` 的 `birthday=YYYY-MM-DD`；空串表示用户还没设置，
//! 页面上显示"点击设置生日"。

use chrono::{Datelike, Local, Months, NaiveDate, Timelike};

/// 生日页一次性算好的展示数据。
#[derive(Clone, Copy)]
pub struct Summary {
    pub years: i32,
    pub days_total: i64,
    pub weeks: i64,
    pub hours: i64,
    pub minutes: i64,
    /// 下一个生日还有多少天；今天是生日时为 0。
    pub next_days: i64,
    pub next_hours: i64,
    pub next_minutes: i64,
    pub next_seconds: i64,
    /// 今天就是生日。
    pub is_today: bool,
    /// 折合：出生至今按 年 / 月 / 周 / 天 / 时 / 分 / 秒 拆开。
    pub fold_years: i32,
    pub fold_months: u32,
    pub fold_weeks: i64,
    pub fold_days: i64,
    pub fold_hours: i64,
    pub fold_minutes: i64,
    pub fold_seconds: i64,
}

/// 解析 `YYYY-MM-DD`；非法、未来日期或过老年份返回 None。
pub fn parse(text: &str) -> Option<NaiveDate> {
    let text = text.trim();
    if text.len() < 8 {
        return None;
    }
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    let today = Local::now().date_naive();
    if date > today || date.year() < 1900 {
        None
    } else {
        Some(date)
    }
}

/// 计算展示数据；未设置或格式不对返回 None。
pub fn summary(text: &str) -> Option<Summary> {
    let birth = parse(text)?;
    let now = Local::now();
    let today = now.date_naive();
    let days_total = (today - birth).num_days();

    let mut years = today.year() - birth.year();
    if (today.month(), today.day()) < (birth.month(), birth.day()) {
        years -= 1;
    }

    let is_today = (today.month(), today.day()) == (birth.month(), birth.day());

    // 下一个生日：2 月 29 日在平年按 2 月 28 日算。
    let this_year = NaiveDate::from_ymd_opt(today.year(), birth.month(), birth.day())
        .or_else(|| NaiveDate::from_ymd_opt(today.year(), birth.month(), 28))?;
    let next = if this_year >= today {
        this_year
    } else {
        NaiveDate::from_ymd_opt(today.year() + 1, birth.month(), birth.day())
            .or_else(|| NaiveDate::from_ymd_opt(today.year() + 1, birth.month(), 28))?
    };

    // 剩余秒数：按"当天零点"算，跨夏令时也只是差一小时，够岛上显示。
    let secs_today = now.time().num_seconds_from_midnight() as i64;
    let remain = ((next - today).num_days() * 86_400 - secs_today).max(0);

    // 折合：从"今年生日"起算剩余的年月日，再拆周 + 天，最后接当前时分秒
    let anniversary = NaiveDate::from_ymd_opt(birth.year() + years, birth.month(), birth.day())
        .or_else(|| NaiveDate::from_ymd_opt(birth.year() + years, birth.month(), 28))
        .unwrap_or(birth);
    let mut months = 0u32;
    while months < 12 {
        match anniversary.checked_add_months(Months::new(months + 1)) {
            Some(d) if d <= today => months += 1,
            _ => break,
        }
    }
    let base = anniversary
        .checked_add_months(Months::new(months))
        .unwrap_or(anniversary);
    let rest_days = (today - base).num_days().max(0);

    Some(Summary {
        years,
        days_total,
        weeks: days_total / 7,
        hours: days_total * 24,
        minutes: days_total * 24 * 60,
        next_days: remain / 86_400,
        next_hours: remain % 86_400 / 3_600,
        next_minutes: remain % 3_600 / 60,
        next_seconds: remain % 60,
        is_today,
        fold_years: years,
        fold_months: months,
        fold_weeks: rest_days / 7,
        fold_days: rest_days % 7,
        fold_hours: now.hour() as i64,
        fold_minutes: now.minute() as i64,
        fold_seconds: now.second() as i64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_and_future_and_bad() {
        assert!(parse("").is_none());
        assert!(parse("abcd-ef-gh").is_none());
        assert!(parse("2999-01-01").is_none());
        assert!(parse("1899-12-31").is_none());
    }

    #[test]
    fn computes_days_and_years() {
        let s = summary("2000-01-01").expect("2000-01-01 必须能解析");
        assert!(s.days_total > 9000, "2026 年已活天数应超过 9000 天");
        assert!((0..=366).contains(&s.next_days), "倒计时应在一年以内");
        assert!((0..24).contains(&s.next_hours));
        assert!((0..60).contains(&s.next_minutes));
        assert!((0..60).contains(&s.next_seconds));
        assert_eq!(s.weeks, s.days_total / 7);
        assert_eq!(s.hours, s.days_total * 24);
        assert!((0..12).contains(&s.fold_months), "折合月份应在 0..12");
        assert!((0..7).contains(&s.fold_days), "折合余数天数应在 0..7");
        assert!((0..24).contains(&s.fold_hours));
        assert_eq!(s.fold_years, s.years);
    }

    #[test]
    fn birthday_today_is_flagged() {
        let today = Local::now().date_naive();
        let text = format!("{}-{:02}-{:02}", today.year() - 20, today.month(), today.day());
        let s = summary(&text).expect("今天作为生日应能解析");
        assert!(s.is_today);
        assert_eq!(s.next_days, 0, "生日当天倒计时天数应为 0");
    }
}
