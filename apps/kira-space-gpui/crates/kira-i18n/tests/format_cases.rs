//! Every format function against what the web's TypeScript answered, per locale and zone.
//! `testdata/format-cases.json` comes from `scripts/format-cases.ts`.

use kira_i18n::Translator;
use kira_i18n::format::{self, NameStyle};
use serde_json::Value;

/// What the web's engine and ICU4X write differently because their CLDR versions differ. The
/// digits and words must still agree; only these characters are ignored.
fn comparable(name: &str, text: &str) -> String {
    match name {
        // CLDR 48 joins date and time with a comma and puts a narrow no-break space before AM/PM.
        "formatDateTime" => text.replace(" at ", ", ").replace('\u{202f}', " "),
        // The comma after the weekday and the period of its abbreviation moved between versions.
        "formatWeekdayDate" | "formatZonedWeekdayClock" => text.replace([',', '.'], ""),
        _ => text.to_owned(),
    }
}

fn float(args: &[Value], index: usize) -> f64 {
    args[index].as_f64().unwrap_or(f64::NAN)
}

fn int(args: &[Value], index: usize) -> i64 {
    args[index].as_i64().unwrap_or_default()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn style(args: &[Value]) -> NameStyle {
    if args[0] == "long" {
        NameStyle::Long
    } else {
        NameStyle::Short
    }
}

fn answer(name: &str, args: &[Value], tr: &Translator, zone: &jiff::tz::TimeZone) -> Option<Value> {
    let locale = tr.locale();
    let text = |s: String| Some(Value::String(s));
    match name {
        "formatBytes" => text(format::bytes(float(args, 0))),
        "formatPercent" => text(format::percent(float(args, 0))),
        "formatDuration" => text(format::duration(tr, float(args, 0))),
        "formatCompactDuration" => text(format::compact_duration(
            tr,
            float(args, 0),
            args[1] == true,
        )),
        "formatElapsed" => text(format::elapsed(float(args, 0))),
        "formatCurrency" => text(format::currency(locale, float(args, 0))),
        "formatCount" => text(format::count_float(locale, float(args, 0))),
        "formatScore" => text(format::score(locale, float(args, 0))),
        "formatRelative" => text(format::relative(tr, int(args, 0), int(args, 1))),
        "formatDateTime" => format::date_time(locale, int(args, 0), zone).map(Value::String),
        "formatWeekdayDate" => format::weekday_date(locale, int(args, 0), zone).map(Value::String),
        "formatClockTime" => format::clock_time(int(args, 0), zone).map(Value::String),
        "formatAgeCompact" => text(format::age_compact(tr, int(args, 0), int(args, 1))),
        "formatAbsoluteUtc" => text(format::absolute_utc(int(args, 0))),
        "formatZonedWeekdayClock" => {
            format::zoned_weekday_clock(locale, int(args, 0), args[1].as_str()?).map(Value::String)
        }
        "weekdayNames" => format::weekday_names(locale, style(args)).map(|v| v.into()),
        "monthNames" => format::month_names(locale, style(args)).map(|v| v.into()),
        "displayValue" => {
            let value = match &args[0] {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            };
            text(format::display_value(value.as_deref()))
        }
        "joinList" => {
            let items = strings(&args[0]);
            let refs: Vec<&str> = items.iter().map(String::as_str).collect();
            text(format::join_list(locale, &refs))
        }
        "joinSentences" => {
            let items = strings(&args[0]);
            let refs: Vec<&str> = items.iter().map(String::as_str).collect();
            text(format::join_sentences(&refs))
        }
        _ => None,
    }
}

#[test]
fn format_functions_match_the_web() {
    let sets: Vec<Value> =
        serde_json::from_str(include_str!("../testdata/format-cases.json")).unwrap_or_default();
    assert_eq!(sets.len(), 4);
    let mut failures = Vec::new();
    let mut checked = 0;
    for set in &sets {
        let locale: format::Locale = set["locale"]
            .as_str()
            .unwrap_or_default()
            .parse()
            .expect("locale");
        let zone =
            format::zone(set["zone"].as_str().unwrap_or("UTC")).unwrap_or(jiff::tz::TimeZone::UTC);
        let tr = Translator::new(locale);
        for case in set["cases"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            let name = case["fn"].as_str().unwrap_or_default();
            let args = case["args"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            if name == "localTimezone" {
                continue;
            }
            let got = answer(name, args, &tr, &zone);
            checked += 1;
            let same = match (&got, &case["out"]) {
                (Some(Value::String(rust)), Value::String(web)) => {
                    comparable(name, rust) == comparable(name, web)
                }
                (Some(rust), web) => rust == web,
                (None, _) => false,
            };
            if !same {
                failures.push(format!(
                    "{name} {} {} {}: web {} rust {got:?}",
                    set["locale"], set["zone"], case["args"], case["out"]
                ));
            }
        }
    }
    assert!(checked > 500, "checked {checked}");
    assert!(
        failures.is_empty(),
        "{} of {checked}:\n{}",
        failures.len(),
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
