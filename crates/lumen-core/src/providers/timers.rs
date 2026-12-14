//! Timers, the stopwatch and alarms: "timer 5 min", "sveglia 7:30", and
//! the entries that open their window.

use jiff::tz::TimeZone;

use super::Provider;
use crate::i18n;
use crate::item::TimerCommand;
use crate::matcher::{self, Query};
use crate::timers::{self, Tab, query};
use crate::{Action, ItemKind, SearchItem};

/// A timer or an alarm written in full is the top hit, like the weather.
const REQUEST_SCORE: u32 = 10_000;

/// Starts a timer or sets an alarm written in the query, and finds the
/// window's three pages by name ("Timer", "Cronometro", "Sveglia") in the
/// active language and in English. Local only.
#[derive(Debug, Clone, Copy, Default)]
pub struct TimersProvider;

impl TimersProvider {
    fn search_at(query: &Query<'_>, now: i64, tz: &TimeZone, out: &mut Vec<SearchItem>) {
        let t = timers::text();
        let with_label = |label: &str, detail: String| {
            if label.is_empty() {
                detail
            } else {
                format!("{label} · {detail}")
            }
        };
        if let Some(request) = query::timer(query.text) {
            let ends = timers::local_time_of(now + request.duration_ms, tz)
                .map_or_else(String::new, |at| i18n::fill(t.ends_at, at));
            out.push(SearchItem {
                id: "timers:start".to_owned(),
                title: i18n::fill(t.start_timer, timers::format_length(request.duration_ms)),
                subtitle: with_label(&request.label, ends),
                kind: ItemKind::Timer,
                action: Action::Timers(TimerCommand::StartTimer {
                    duration_ms: request.duration_ms,
                    label: request.label,
                }),
                secondary_action: None,
                score: REQUEST_SCORE,
            });
        }
        if let Some(request) = query::alarm(query.text) {
            let rings = timers::next_occurrence(request.hour, request.minute, now, tz)
                .map_or_else(String::new, |at| {
                    i18n::fill(t.rings_in, timers::format_until(at - now))
                });
            out.push(SearchItem {
                id: "timers:alarm".to_owned(),
                title: i18n::fill(
                    t.set_alarm,
                    timers::format_time_of_day(request.hour, request.minute),
                ),
                subtitle: with_label(&request.label, rings),
                kind: ItemKind::Timer,
                action: Action::Timers(TimerCommand::SetAlarm {
                    hour: request.hour,
                    minute: request.minute,
                    label: request.label,
                }),
                secondary_action: None,
                score: REQUEST_SCORE,
            });
        }
        for tab in Tab::ALL {
            let candidates = timers::keyword_texts().flat_map(|t| {
                let (command, extra) = match tab {
                    Tab::Timer => (&t.timer, None),
                    Tab::Stopwatch => (&t.stopwatch, None),
                    Tab::Alarm => (&t.alarm, Some(t.alarms_tab)),
                };
                std::iter::once(command.title)
                    .chain(command.keywords.iter().copied())
                    .chain(extra)
            });
            let Some(score) = matcher::best_score(query, candidates) else {
                continue;
            };
            let (title, subtitle, id) = match tab {
                Tab::Timer => (t.timer.title, t.timer_subtitle, "timers:timer"),
                Tab::Stopwatch => (t.stopwatch.title, t.stopwatch_subtitle, "timers:stopwatch"),
                Tab::Alarm => (t.alarm.title, t.alarm_subtitle, "timers:alarms"),
            };
            out.push(SearchItem {
                id: id.to_owned(),
                title: title.to_owned(),
                subtitle: subtitle.to_owned(),
                kind: ItemKind::Timer,
                action: Action::Timers(TimerCommand::Open(tab)),
                secondary_action: None,
                score,
            });
        }
    }
}

impl Provider for TimersProvider {
    fn name(&self) -> &'static str {
        "timers"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        Self::search_at(query, timers::now_ms(), &TimeZone::system(), out);
    }
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::*;
    use crate::i18n::{Lang, scoped};

    fn search(raw: &str) -> Vec<SearchItem> {
        let tz = TimeZone::get("Europe/Rome").unwrap();
        // 2026-12-13 20:00 in Rome.
        let now = "2026-12-13T19:00:00Z"
            .parse::<Timestamp>()
            .unwrap()
            .as_millisecond();
        let mut out = Vec::new();
        TimersProvider::search_at(&Query::parse(raw).unwrap(), now, &tz, &mut out);
        out
    }

    #[test]
    fn timers_and_alarms_are_top_hits() {
        let _it = scoped(Lang::It);
        let found = search("timer 5 min pasta");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Avvia un timer di 5 min");
        assert_eq!(found[0].subtitle, "pasta · Finisce alle 20:05");
        assert_eq!(found[0].score, REQUEST_SCORE);
        assert_eq!(
            found[0].action,
            Action::Timers(TimerCommand::StartTimer {
                duration_ms: 300_000,
                label: "pasta".into()
            })
        );
        let found = search("sveglia 7:30");
        assert_eq!(found[0].title, "Imposta una sveglia alle 07:30");
        assert_eq!(found[0].subtitle, "Suona tra 11 h 30 min");
    }

    #[test]
    fn pages_are_found_by_name() {
        let _it = scoped(Lang::It);
        let open = |raw: &str| {
            search(raw)
                .into_iter()
                .filter_map(|i| match i.action {
                    Action::Timers(TimerCommand::Open(tab)) => Some(tab),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(open("timer"), [Tab::Timer]);
        assert_eq!(open("crono"), [Tab::Stopwatch]);
        assert_eq!(open("stopwatch"), [Tab::Stopwatch]);
        assert_eq!(open("sveglie"), [Tab::Alarm]);
        assert_eq!(open("alarm"), [Tab::Alarm]);
        assert!(open("notepad").is_empty());
    }
}
