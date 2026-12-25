//! `index.yaml` of a Helm repository, read as a hostile text: one pass, no
//! tree, only the fields a pick needs, and no word of it in an error.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use saphyr_parser::{BufferedInput, Event, Parser, ScalarStyle};
use serde::Deserialize;
use serde::de::value::MapAccessDeserializer;
use serde::de::{DeserializeSeed, Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::oci::chart::is_helm_exact;
use crate::yaml::{MAX_DEPTH, is_number};

/// Entries read per index, kept or not (D741).
pub(crate) const MAX_VERSIONS: usize = 200_000;
/// Masterminds' limit for a version text.
const MAX_VERSION_BYTES: usize = 256;

/// Characters the YAML parser may read without giving an event: it holds a
/// flow collection that may be a key as a whole, at about 128 bytes per
/// character (D749).
const MAX_PENDING: usize = 256 * 1024;

/// How long the YAML parser may take. Its work is not linear in the size, and
/// between two looks at the time lies at most [`MAX_PENDING`].
const MAX_TIME: Duration = Duration::from_secs(30);

const NOT_AN_INDEX: &str = "index.yaml: not a repository index";
const DUPLICATE_KEY: &str = "index.yaml: duplicate key";
const NUMBER: &str = "index.yaml: chart version is an unquoted number";
const ALIAS: &str = "index.yaml: aliases are not supported";
const TOO_DEEP: &str = "index.yaml: nested too deeply";
const TOO_MANY: &str = "index.yaml: more than 200000 chart versions";
const TOO_LARGE: &str = "index.yaml: flow collection or scalar too large";
const TOO_SLOW: &str = "index.yaml: parsing took longer than 30 s";

/// The versions of each chart in file order, with their release times
/// (unix seconds, `None` = unknown).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Index(HashMap<String, Vec<(String, Option<i64>)>>);

impl Index {
    /// `None`: the chart is not in the index.
    pub(crate) fn versions(&self, chart: &str) -> Option<&[(String, Option<i64>)]> {
        self.0.get(chart).map(Vec::as_slice)
    }
}

/// The entries that Helm keeps. A text that Helm refuses is refused where
/// passing over a part of it could change a pick (D748). `elapsed` is the
/// time since the call.
pub(crate) fn parse(text: &str, elapsed: &dyn Fn() -> Duration) -> Result<Index, String> {
    let bare = text.strip_prefix('\u{feff}').unwrap_or(text).trim_start();
    if bare.starts_with('{') {
        json(bare)
    } else {
        Yaml::new(text, elapsed).index()
    }
}

/// What decides about one entry of a chart; `None` = absent or null.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Item {
    name: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    version: Option<String>,
    created: Option<String>,
    /// Whether `urls` has an element; they are never used (D729).
    #[serde(deserialize_with = "has_elements")]
    urls: bool,
}

impl Item {
    /// The version and its release time, if Helm keeps the entry.
    fn kept(self) -> Option<(String, Option<i64>)> {
        let name = self.name.unwrap_or_default();
        let kind = self.kind.unwrap_or_default();
        let version = self.version?;
        let keep = !name.is_empty()
            && !name.contains('/')
            && matches!(kind.as_str(), "" | "application" | "library")
            && version.len() <= MAX_VERSION_BYTES
            && is_helm_exact(&version)
            && self.urls;
        let created = self
            .created
            .and_then(|c| crate::ver::age::parse_rfc3339_unix(&c))
            // Go's zero time means "not set".
            .filter(|&t| t > 0);
        keep.then_some((version, created))
    }
}

/// A JSON index (D749): read by its own parser, because the YAML one holds
/// a whole flow collection. An error of `serde_json` may quote the text, so
/// each gets the fixed one. A key we read that comes twice is refused,
/// stricter than Helm.
fn json(text: &str) -> Result<Index, String> {
    let mut json = serde_json::Deserializer::from_str(text);
    let count = Count::default();
    json.deserialize_map(JsonIndex(&count))
        .and_then(|index| json.end().map(|()| index))
        .map_err(|_| {
            if count.is_over() {
                TOO_MANY
            } else {
                NOT_AN_INDEX
            }
            .into()
        })
}

/// What a JSON index has given so far. A chart without a version takes
/// memory too.
#[derive(Default)]
struct Count {
    charts: Cell<usize>,
    items: Cell<usize>,
}

impl Count {
    /// Tells this limit from an error of the text.
    fn is_over(&self) -> bool {
        self.charts.get().max(self.items.get()) > MAX_VERSIONS
    }
}

fn one_more(n: &Cell<usize>) -> Result<(), &'static str> {
    n.set(n.get() + 1);
    if n.get() > MAX_VERSIONS {
        return Err(TOO_MANY);
    }
    Ok(())
}

struct JsonIndex<'a>(&'a Count);

impl<'de> Visitor<'de> for JsonIndex<'_> {
    type Value = Index;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an index")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Index, A::Error> {
        let (mut api_version, mut entries) = (None, None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "apiVersion" if api_version.is_none() => {
                    api_version = Some(map.next_value::<Option<String>>()?);
                }
                "entries" if entries.is_none() => {
                    entries = Some(map.next_value_seed(JsonEntries(self.0))?);
                }
                "apiVersion" | "entries" => return Err(A::Error::custom(DUPLICATE_KEY)),
                _ => drop(map.next_value::<IgnoredAny>()?),
            }
        }
        match api_version.flatten() {
            Some(v) if !v.is_empty() => Ok(entries.unwrap_or_default()),
            _ => Err(A::Error::custom(NOT_AN_INDEX)),
        }
    }
}

struct JsonEntries<'a>(&'a Count);

impl<'de> DeserializeSeed<'de> for JsonEntries<'_> {
    type Value = Index;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Index, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for JsonEntries<'_> {
    type Value = Index;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the charts")
    }

    fn visit_unit<E>(self) -> Result<Index, E> {
        Ok(Index::default())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Index, A::Error> {
        let mut index = Index::default();
        while let Some(chart) = map.next_key::<String>()? {
            one_more(&self.0.charts).map_err(A::Error::custom)?;
            let versions = map.next_value_seed(JsonItems(self.0))?;
            if index.0.insert(chart, versions).is_some() {
                return Err(A::Error::custom(DUPLICATE_KEY));
            }
        }
        Ok(index)
    }
}

struct JsonItems<'a>(&'a Count);

impl<'de> DeserializeSeed<'de> for JsonItems<'_> {
    type Value = Vec<(String, Option<i64>)>;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for JsonItems<'_> {
    type Value = Vec<(String, Option<i64>)>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the versions of a chart")
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(Vec::new())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Self::Value, A::Error> {
        let mut kept = Vec::new();
        while let Some(item) = items.next_element::<Option<JsonItem>>()? {
            one_more(&self.0.items).map_err(A::Error::custom)?;
            kept.extend(item.and_then(|JsonItem(item)| item.kept()));
        }
        Ok(kept)
    }
}

/// An [`Item`] written as a JSON object. The derived `Item` would also take
/// an array of its fields, which Go refuses.
struct JsonItem(Item);

impl<'de> Deserialize<'de> for JsonItem {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = JsonItem;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<JsonItem, A::Error> {
                Item::deserialize(MapAccessDeserializer::new(map)).map(JsonItem)
            }
        }
        d.deserialize_map(Object)
    }
}

/// Whether the array has an element; none is stored.
fn has_elements<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    struct Any;
    impl<'de> Visitor<'de> for Any {
        type Value = bool;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an array")
        }

        fn visit_unit<E>(self) -> Result<bool, E> {
            Ok(false)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<bool, A::Error> {
            let mut any = false;
            while items.next_element::<IgnoredAny>()?.is_some() {
                any = true;
            }
            Ok(any)
        }
    }
    d.deserialize_any(Any)
}

/// The text on its way to the YAML parser: it ends after [`MAX_PENDING`]
/// characters without an event.
struct Feed<'a> {
    text: std::str::Chars<'a>,
    /// Characters given out since the last event.
    pending: Rc<Cell<usize>>,
}

impl Iterator for Feed<'_> {
    type Item = char;

    fn next(&mut self) -> Option<char> {
        let pending = self.pending.get();
        if pending == MAX_PENDING {
            return None;
        }
        self.pending.set(pending + 1);
        self.text.next()
    }
}

/// The first document of a YAML index, read event by event. Each method
/// reads one node, whose first event is the next one.
struct Yaml<'a> {
    events: Parser<'a, BufferedInput<Feed<'a>>>,
    /// As in [`Feed`].
    pending: Rc<Cell<usize>>,
    /// As in [`parse`].
    elapsed: &'a dyn Fn() -> Duration,
    /// The open collections.
    depth: usize,
    /// Entries of charts so far, kept or not.
    items: usize,
    /// A key of an index was seen, so a syntax error is one of an index.
    is_index: bool,
}

impl<'a> Yaml<'a> {
    fn new(text: &'a str, elapsed: &'a dyn Fn() -> Duration) -> Self {
        let pending = Rc::default();
        let feed = Feed {
            text: text.chars(),
            pending: Rc::clone(&pending),
        };
        Self {
            events: Parser::new_from_iter(feed),
            pending,
            elapsed,
            depth: 0,
            items: 0,
            is_index: false,
        }
    }

    fn next(&mut self) -> Result<Event<'a>, String> {
        let event = self.events.next();
        // Before the count starts anew: after the cut the parser still gives
        // the events it holds.
        if self.pending.get() == MAX_PENDING {
            return Err(TOO_LARGE.into());
        }
        if (self.elapsed)() > MAX_TIME {
            return Err(TOO_SLOW.into());
        }
        self.pending.set(0);
        let event = match event {
            Some(Ok((event, _))) => event,
            Some(Err(e)) if self.is_index => {
                let line = e.marker().line();
                return Err(format!("index.yaml: invalid YAML at line {line}"));
            }
            Some(Err(_)) | None => return Err(NOT_AN_INDEX.into()),
        };
        match event {
            Event::MappingStart(..) | Event::SequenceStart(..) => self.depth += 1,
            Event::MappingEnd | Event::SequenceEnd => self.depth -= 1,
            _ => {}
        }
        if self.depth > MAX_DEPTH {
            return Err(TOO_DEEP.into());
        }
        Ok(event)
    }

    fn index(mut self) -> Result<Index, String> {
        loop {
            match self.next()? {
                Event::StreamStart | Event::DocumentStart(_) => {}
                Event::MappingStart(..) => break,
                _ => return Err(NOT_AN_INDEX.into()),
            }
        }
        let mut index = Index::default();
        let mut api_version = None;
        let mut seen = HashSet::new();
        while let Some(key) = self.key(&mut seen)? {
            self.is_index |= matches!(key.as_str(), "apiVersion" | "entries");
            match key.as_str() {
                "apiVersion" => api_version = self.text()?,
                "entries" => index = self.entries()?,
                _ => self.skip()?,
            }
        }
        self.next()?; // the document's end: nothing is wrong behind the map
        match api_version {
            Some(v) if !v.is_empty() => Ok(index),
            _ => Err(NOT_AN_INDEX.into()),
        }
    }

    fn entries(&mut self) -> Result<Index, String> {
        let mut index = Index::default();
        match self.next()? {
            Event::MappingStart(..) => {}
            other => return null(&other).map(|()| index),
        }
        let mut seen = HashSet::new();
        while let Some(chart) = self.key(&mut seen)? {
            let versions = self.items()?;
            index.0.insert(chart, versions);
        }
        Ok(index)
    }

    /// The kept entries of one chart.
    fn items(&mut self) -> Result<Vec<(String, Option<i64>)>, String> {
        let mut kept = Vec::new();
        match self.next()? {
            Event::SequenceStart(..) => {}
            other => return null(&other).map(|()| kept),
        }
        loop {
            let event = self.next()?;
            if event == Event::SequenceEnd {
                return Ok(kept);
            }
            self.items += 1;
            if self.items > MAX_VERSIONS {
                return Err(TOO_MANY.into());
            }
            match event {
                Event::MappingStart(..) => kept.extend(self.item()?.kept()),
                other => null(&other)?,
            }
        }
    }

    /// The rest of an entry whose start was read.
    fn item(&mut self) -> Result<Item, String> {
        let mut item = Item::default();
        let mut seen = HashSet::new();
        while let Some(key) = self.key(&mut seen)? {
            match key.as_str() {
                "name" => item.name = self.text()?,
                "type" => item.kind = self.text()?,
                "created" => item.created = self.text()?,
                "urls" => item.urls = self.has_elements()?,
                "version" => match self.scalar()? {
                    Some((_, true)) => return Err(NUMBER.into()),
                    other => item.version = other.map(|(text, _)| text),
                },
                _ => self.skip()?,
            }
        }
        Ok(item)
    }

    /// The next key of the open mapping, `None` at its end. A merge key
    /// could bring any key.
    fn key(&mut self, seen: &mut HashSet<String>) -> Result<Option<String>, String> {
        let key = match self.next()? {
            Event::MappingEnd => return Ok(None),
            Event::Scalar(key, ..) if key != "<<" => key.into_owned(),
            Event::Scalar(..) | Event::Alias(_) => return Err(ALIAS.into()),
            _ => return Err(NOT_AN_INDEX.into()),
        };
        if seen.len() == MAX_VERSIONS {
            return Err(TOO_MANY.into());
        }
        if !seen.insert(key.clone()) {
            return Err(DUPLICATE_KEY.into());
        }
        Ok(Some(key))
    }

    /// A scalar and whether Go reads it as a number; `None` = null.
    fn scalar(&mut self) -> Result<Option<(String, bool)>, String> {
        match self.next()? {
            Event::Scalar(text, style, _, tag) if !is_null(&text, style) => {
                let number = style == ScalarStyle::Plain && tag.is_none() && is_number(&text);
                Ok(Some((text.into_owned(), number)))
            }
            other => null(&other).map(|()| None),
        }
    }

    fn text(&mut self) -> Result<Option<String>, String> {
        Ok(self.scalar()?.map(|(text, _)| text))
    }

    /// Whether a sequence has an element.
    fn has_elements(&mut self) -> Result<bool, String> {
        match self.next()? {
            Event::SequenceStart(..) => {}
            other => return null(&other).map(|()| false),
        }
        let (open, mut any) = (self.depth, false);
        loop {
            self.next()?;
            if self.depth < open {
                return Ok(any);
            }
            any = true;
        }
    }

    /// Passes over a node; an alias in it is not followed.
    fn skip(&mut self) -> Result<(), String> {
        let open = self.depth;
        self.next()?;
        while self.depth > open {
            self.next()?;
        }
        Ok(())
    }
}

fn is_null(text: &str, style: ScalarStyle) -> bool {
    style == ScalarStyle::Plain && matches!(text, "" | "~" | "null" | "Null" | "NULL")
}

/// `event` stands where Go accepts, besides what the caller has handled,
/// only null.
fn null(event: &Event<'_>) -> Result<(), String> {
    match event {
        Event::Scalar(text, style, ..) if is_null(text, *style) => Ok(()),
        Event::Alias(_) => Err(ALIAS.into()),
        _ => Err(NOT_AN_INDEX.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Index, String> {
        super::parse(text, &|| Duration::ZERO)
    }

    /// An index with one chart, `redis`, whose entries are `items`.
    fn with(items: &str) -> String {
        format!("apiVersion: v1\nentries:\n  redis:\n{items}")
    }

    fn redis(text: &str) -> Vec<(String, Option<i64>)> {
        let index = parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        index.versions("redis").expect("redis").to_vec()
    }

    fn names(text: &str) -> Vec<String> {
        redis(text).into_iter().map(|(v, _)| v).collect()
    }

    #[test]
    fn index_reads_versions() {
        let text = "\
apiVersion: v1
entries:
  other:
  - name: other
    version: 9.0.0
    urls: [other-9.0.0.tgz]
  redis:
  - apiVersion: v2
    appVersion: \"7.0\"
    created: \"2024-05-06T07:08:09.123456789Z\"
    dependencies:
    - name: common
      repository: https://r/x
      version: 2.x.x
    description: a # b
    digest: abc
    name: redis
    type: application
    urls:
    - https://r/x/redis-1.2.7.tgz
    version: 1.2.7
  - created: 2024-05-06T09:08:09.1+02:00
    name: redis
    type: library
    urls:
    - redis-1.10.0.tgz
    version: '1.10.0'
  - {name: redis, type: '', version: v1.3.0-rc.1+b1, urls: [a, b], created: 0001-01-01T00:00:00Z}
  - {name: redis, version: 1.2, urls: [a]}
  empty: []
  nothing:
generated: 2024-05-06T07:08:09Z
"
        .replace("version: 1.2,", "version: \"1.2\",");
        let at = 1_714_979_289;
        let want = [
            ("1.2.7", Some(at)),
            ("1.10.0", Some(at)),
            ("v1.3.0-rc.1+b1", None),
            ("1.2", None),
        ];
        assert_eq!(redis(&text), want.map(|(v, t)| (v.to_string(), t)));
        assert_eq!(redis(&text.replace('\n', "\r\n")), redis(&text));
        let index = parse(&text).unwrap();
        assert_eq!(index.versions("other").map(<[_]>::len), Some(1));
        assert_eq!(index.versions("empty").map(<[_]>::len), Some(0));
        assert_eq!(index.versions("nothing").map(<[_]>::len), Some(0));
        assert_eq!(index.versions("generated"), None);
        for created in ["yesterday", "", "~", "2024-05-06", "0"] {
            let item =
                format!("  - {{name: redis, version: 1.0.0, urls: [a], created: {created}}}\n");
            assert_eq!(redis(&with(&item)), [("1.0.0".into(), None)], "{created}");
        }
    }

    #[test]
    fn index_without_entries_is_empty() {
        for text in [
            "apiVersion: v1\n",
            "apiVersion: v1\nentries:\n",
            "apiVersion: 1\nentries: {}",
        ] {
            assert_eq!(parse(text), Ok(Index::default()), "{text}");
        }
    }

    #[test]
    fn index_drops_what_helm_drops() {
        let dropped = [
            "version: 1.0.0, urls: [a]",
            "name: , version: 1.0.0, urls: [a]",
            "name: '', version: 1.0.0, urls: [a]",
            "name: a/redis, version: 1.0.0, urls: [a]",
            "name: redis, type: plugin, version: 1.0.0, urls: [a]",
            "name: redis, type: Application, version: 1.0.0, urls: [a]",
            "name: redis, urls: [a]",
            "name: redis, version: , urls: [a]",
            "name: redis, version: ~, urls: [a]",
            "name: redis, version: 1.0.0.0, urls: [a]",
            "name: redis, version: latest, urls: [a]",
            "name: redis, version: ' 1.0.0', urls: [a]",
            "name: redis, version: 1.0.0",
            "name: redis, version: 1.0.0, urls: ",
            "name: redis, version: 1.0.0, urls: ~",
            "name: redis, version: 1.0.0, urls: []",
        ];
        for item in dropped {
            let text = with(&format!(
                "  - {{{item}}}\n  - {{name: redis, version: 2.0.0, urls: [a]}}\n"
            ));
            assert_eq!(names(&text), ["2.0.0"], "{item}");
        }
        let text = with("  -\n  - ~\n  - {name: redis, version: 2.0.0, urls: [a]}\n  - null\n");
        assert_eq!(names(&text), ["2.0.0"]);
        // The version of a nested map is not the entry's.
        let text =
            with("  - name: redis\n    urls: [a]\n    dependencies:\n    - version: 1.0.0\n");
        assert_eq!(names(&text), [""; 0]);
    }

    #[test]
    fn index_refuses_what_helm_refuses() {
        const TWICE: &str = DUPLICATE_KEY;
        assert_eq!(NOT_AN_INDEX, "index.yaml: not a repository index");
        assert_eq!(NUMBER, "index.yaml: chart version is an unquoted number");
        assert_eq!(TWICE, "index.yaml: duplicate key");
        let item = "name: redis, urls: [a], version: ";
        let rows = [
            (with(&format!("  - {{{item}1.10}}\n")), NUMBER),
            (with(&format!("  - {{{item}1}}\n")), NUMBER),
            (with("  - version: 1.10\n    type: plugin\n"), NUMBER),
            (
                with(&format!("  - {{{item}1.0.0, version: 2.0.0}}\n")),
                TWICE,
            ),
            (
                with(&format!("  - {{{item}1.0.0, home: a, home: b}}\n")),
                TWICE,
            ),
            (with("  - ~\n  redis: []\n"), TWICE),
            (with("  - ~\nentries: {}\n"), TWICE),
            (with("  - ~\nx: 1\nx: 2\n"), TWICE),
            ("entries: {}\n".into(), NOT_AN_INDEX),
            ("apiVersion:\nentries: {}\n".into(), NOT_AN_INDEX),
            ("apiVersion: ''\nentries: {}\n".into(), NOT_AN_INDEX),
            // Helm cannot read these shapes either.
            ("apiVersion: v1\nentries: []\n".into(), NOT_AN_INDEX),
            ("apiVersion: v1\nentries: x\n".into(), NOT_AN_INDEX),
            (
                "apiVersion: v1\nentries: {redis: {}}\n".into(),
                NOT_AN_INDEX,
            ),
            (with("  - 1.0.0\n"), NOT_AN_INDEX),
            (with("  - [a]\n"), NOT_AN_INDEX),
            (with("  - version: [1.0.0]\n"), NOT_AN_INDEX),
            (with("  - urls: a\n"), NOT_AN_INDEX),
            (with("  - ? [a]\n    : b\n"), NOT_AN_INDEX),
            ("- a\n".into(), NOT_AN_INDEX),
            ("".into(), NOT_AN_INDEX),
            ("# nothing\n".into(), NOT_AN_INDEX),
        ];
        for (text, want) in rows {
            assert_eq!(parse(&text), Err(want.to_string()), "{text}");
        }
        let text = with("  - {name: redis\n  - ]\n");
        let e = parse(&text).unwrap_err();
        assert!(e.starts_with("index.yaml: invalid YAML at line "), "{e}");
    }

    #[test]
    fn index_first_document_only() {
        let first = with("  - {name: redis, version: 1.0.0, urls: [a]}\n");
        for rest in [
            "---\napiVersion: v1\nentries: {redis: []}\n",
            "...\n---\n]\n",
        ] {
            assert_eq!(names(&format!("---\n{first}{rest}")), ["1.0.0"]);
        }
    }

    /// (version, created) of `n` entries.
    fn many(n: usize) -> impl Iterator<Item = (String, String)> {
        (0..n).map(|i| {
            let day = i % 28 + 1;
            let created = format!("2024-02-{day:02}T00:00:{:02}.5Z", i % 60);
            (format!("1.{}.{}", i / 100, i % 100), created)
        })
    }

    fn json_of(items: &str) -> String {
        format!(r#"{{"apiVersion": "v1", "generated": [{{}}], "entries": {{"redis": [{items}]}}}}"#)
    }

    #[test]
    fn index_json_equals_yaml() {
        let yaml: String = many(5000)
            .map(|(v, c)| {
                format!(
                    "  - created: \"{c}\"\n    name: redis\n    urls:\n    - a\n    version: {v}\n"
                )
            })
            .collect();
        let json: Vec<String> = many(5000)
            .map(|(v, c)| {
                format!(
                    r#"{{"created": "{c}", "name": "redis", "home": {{"version": 1}}, "urls": ["a", 1], "version": "{v}"}}"#
                )
            })
            .collect();
        let (yaml, json) = (with(&yaml), json_of(&json.join(",\n")));
        assert!(json.len() > 256 * 1024);
        let want = parse(&yaml).unwrap();
        assert_eq!(want.versions("redis").unwrap().len(), 5000);
        assert!(
            want.versions("redis")
                .unwrap()
                .iter()
                .all(|v| v.1.is_some())
        );
        assert_eq!(parse(&json).as_ref(), Ok(&want));
        for blanks in ["\u{feff}", " \r\n\t", "\u{feff} \n"] {
            assert_eq!(parse(&format!("{blanks}{json}\n ")).as_ref(), Ok(&want));
        }
        assert_eq!(parse(&format!("\u{feff}{yaml}")).as_ref(), Ok(&want));
    }

    #[test]
    fn index_json_drops_what_helm_drops() {
        let dropped = [
            "null",
            "{}",
            r#"{"version": "1.0.0", "urls": ["a"]}"#,
            r#"{"name": null, "version": "1.0.0", "urls": ["a"]}"#,
            r#"{"name": "a/redis", "version": "1.0.0", "urls": ["a"]}"#,
            r#"{"name": "redis", "type": "plugin", "version": "1.0.0", "urls": ["a"]}"#,
            r#"{"name": "redis", "version": "latest", "urls": ["a"]}"#,
            r#"{"name": "redis", "version": null, "urls": ["a"]}"#,
            r#"{"name": "redis", "version": "1.0.0"}"#,
            r#"{"name": "redis", "version": "1.0.0", "urls": null}"#,
            r#"{"name": "redis", "version": "1.0.0", "urls": []}"#,
        ];
        let kept = r#"{"name": "redis", "type": "", "version": "2.0.0", "urls": [null]}"#;
        for item in dropped {
            assert_eq!(
                names(&json_of(&format!("{item}, {kept}"))),
                ["2.0.0"],
                "{item}"
            );
        }
        for entries in ["null", "{}"] {
            let text = format!(r#"{{"entries": {entries}, "apiVersion": "v1"}}"#);
            assert_eq!(parse(&text), Ok(Index::default()));
        }
        assert_eq!(parse(r#"{"apiVersion": "v1"}"#), Ok(Index::default()));
        let index = parse(r#"{"apiVersion": "v1", "entries": {"a": null}}"#).unwrap();
        assert_eq!(index.versions("a"), Some(&[][..]));
    }

    #[test]
    fn index_json_refuses() {
        let whole = json_of(r#"{"name": "redis", "version": "1.0.0", "urls": ["a"]}"#);
        assert_eq!(names(&whole), ["1.0.0"]);
        let rows = [
            json_of(r#"{"name": "redis", "version": 1.10, "urls": ["a"]}"#),
            json_of(r#"{"version": ["1.0.0"]}"#),
            json_of(r#"{"urls": "a"}"#),
            json_of(r#""1.0.0""#),
            // An entry as the array of its fields.
            json_of(r#"["redis", "application", "9.9.9", null, ["a"]]"#),
            json_of("[]"),
            // A duplicate key: stricter than Helm, where the last one wins.
            json_of(r#"{"version": "1.0.0", "version": "2.0.0"}"#),
            r#"{"apiVersion": "v1", "entries": {"a": [], "a": []}}"#.into(),
            r#"{"apiVersion": "v1", "entries": {}, "entries": {}}"#.into(),
            r#"{"apiVersion": "v1", "apiVersion": "v1"}"#.into(),
            r#"{"entries": {}}"#.into(),
            r#"{"apiVersion": "", "entries": {}}"#.into(),
            r#"{"apiVersion": null, "entries": {}}"#.into(),
            r#"{"apiVersion": "v1", "entries": []}"#.into(),
            format!("{whole} x"),
            format!("{whole}{whole}"),
            whole[..whole.len() - 1].into(),
            // A YAML flow map; Helm reads the second one.
            "{a: b}".into(),
            "{apiVersion: v1, entries: {}}".into(),
        ];
        for text in rows {
            assert_eq!(parse(&text), Err(NOT_AN_INDEX.into()), "{text}");
        }
    }

    #[test]
    fn index_limits() {
        let max = MAX_VERSIONS;
        assert_eq!(
            TOO_MANY,
            format!("index.yaml: more than {max} chart versions")
        );
        assert_eq!(parse(&with(&"  -\n".repeat(max))).map(|_| ()), Ok(()));
        let nulls = |n: usize| json_of(&vec!["null"; n].join(","));
        assert_eq!(parse(&nulls(max)).map(|_| ()), Ok(()));
        let half = "  -\n".repeat(max / 2);
        let kept = r#"{"name":"r","version":"1.0.0","urls":[0]}"#;
        let charts: String = (0..=max).map(|i| format!("\n  c{i}:")).collect();
        let json_charts: Vec<String> = (0..=max).map(|i| format!("\"{i}\":[]")).collect();
        let rows = [
            (with(&"  -\n".repeat(max + 1)), TOO_MANY),
            (with(&format!("{half}  other:\n{half}  -\n")), TOO_MANY),
            (nulls(max + 1), TOO_MANY),
            (json_of(&vec![kept; max + 1].join(",")), TOO_MANY),
            // Charts without a version take memory too.
            (format!("apiVersion: v1\nentries:{charts}\n"), TOO_MANY),
            (
                format!(
                    r#"{{"apiVersion":"v1","entries":{{{}}}}}"#,
                    json_charts.join(",")
                ),
                TOO_MANY,
            ),
        ];
        for (text, want) in rows {
            assert_eq!(
                parse(&text).map(|_| ()),
                Err(want.into()),
                "{}",
                &text[..60]
            );
        }
    }

    #[test]
    fn index_depth_is_limited() {
        // The map of the index is the first level.
        let deep = |levels: usize| format!("apiVersion: v1\nx:\n  {}a\n", "- ".repeat(levels - 1));
        assert_eq!(parse(&deep(MAX_DEPTH)), Ok(Index::default()));
        assert_eq!(parse(&deep(MAX_DEPTH + 1)), Err(TOO_DEEP.into()));
        let flow = format!("apiVersion: v1\nx: {}\n", "[".repeat(100_000));
        assert!(parse(&flow).is_err());
    }

    /// An alias where a version or its fate could hide.
    #[test]
    fn index_refuses_aliases_on_its_path() {
        let entries = |rest: &str| format!("apiVersion: v1\nx: &a {{b: [c]}}\n{rest}\n");
        let item =
            |field: &str| entries(&format!("entries:\n  redis:\n  - name: redis\n    {field}"));
        let rows = [
            entries("entries: *a"),
            entries("entries:\n  redis: *a"),
            entries("entries:\n  redis:\n  - *a"),
            entries("<<: *a"),
            entries("entries:\n  <<: *a"),
            item("<<: *a"),
            item("*a : b"),
            item("type: *a"),
            item("version: *a"),
            item("urls: *a"),
            item("created: *a"),
            entries("entries:\n  redis:\n  - name: *a"),
        ];
        for text in rows {
            assert_eq!(parse(&text), Err(ALIAS.into()), "{text}");
        }
        // Elsewhere it is passed over, not followed.
        let mut bomb = String::from("x0: &b0 [0, 0]\n");
        for i in 0..200 {
            let next = format!("x{}: &b{} [*b{i}, *b{i}, *b{i}]\n", i + 1, i + 1);
            bomb.push_str(&next);
        }
        let start = std::time::Instant::now();
        let text = format!(
            "apiVersion: v1\n{bomb}entries:\n  redis:\n  \
             - {{name: redis, version: 1.0.0, home: *b200, urls: [*b200]}}\n"
        );
        assert_eq!(names(&text), ["1.0.0"]);
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn index_drops_a_long_version() {
        let long = |n: usize| format!("1.0.0-{}", "a".repeat(n - 6));
        let item = |v: &str| format!("  - {{name: redis, version: {v}, urls: [a]}}\n");
        let text = with(&(item(&long(256)) + &item(&long(257))));
        assert_eq!(names(&text), [long(256)]);
    }

    #[test]
    fn index_refuses_another_page() {
        let pages = [
            "<!DOCTYPE html>\n<html lang=\"en\">\n<body class=\"a: b\">\n<p>Sign in: x</p>\n",
            "<html>\n<style>a { b: c; }</style>\n\t<p>&copy; *x</p></html>",
            "<p>Status: down</p>\n<p>\n",
            "Not found",
            "404: Not Found",
            "\u{0}\u{1}",
        ];
        for page in pages {
            assert_eq!(parse(page), Err(NOT_AN_INDEX.into()), "{page:?}");
        }
    }

    #[test]
    fn index_flow_is_bounded() {
        let zeros = |n: usize| format!("[{}0]", "0,".repeat(n));
        // A list item, which the parser reads ahead: it may be a key.
        let text = format!("apiVersion: v1\nx:\n- {}\n", zeros(4 << 20));
        let yaml = Yaml::new(&text, &|| Duration::ZERO);
        let pending = Rc::clone(&yaml.pending);
        assert_eq!(yaml.index(), Err(TOO_LARGE.into()));
        assert_eq!(pending.get(), MAX_PENDING);
        let scalar = "a ".repeat(1 << 20);
        for text in [
            format!("apiVersion: v1\nx: \"{scalar}\"\n"),
            format!("apiVersion: v1\nx: |\n  {scalar}\n"),
            format!("apiVersion: v1\n# {scalar}\nx: 1\n"),
        ] {
            assert_eq!(parse(&text), Err(TOO_LARGE.into()), "{}", &text[..24]);
        }
        // Only what has no event counts.
        let text = format!(
            "apiVersion: v1\nx:\n{}",
            format!("- {}\n", zeros(9999)).repeat(20)
        );
        assert_eq!(parse(&text), Ok(Index::default()));
    }

    /// The parser moves half of what it holds for each nested key, so the
    /// size limits alone leave minutes of work (review M1).
    #[test]
    fn index_time_is_bounded() {
        assert_eq!(TOO_SLOW, "index.yaml: parsing took longer than 30 s");
        let zeros = "0,".repeat(1000);
        let (open, close) = ("[".repeat(100), "]: 1".repeat(100));
        let unit = format!("- [{zeros}{open}{zeros}0{close}]\n");
        let text = format!("apiVersion: v1\nx:\n{}", unit.repeat(3));
        assert_eq!(super::parse(&text, &|| MAX_TIME), Ok(Index::default()));
        // One second passes between two events.
        let seconds = Cell::new(0);
        let elapsed = || {
            seconds.set(seconds.get() + 1);
            Duration::from_secs(seconds.get())
        };
        assert_eq!(super::parse(&text, &elapsed), Err(TOO_SLOW.into()));
        assert_eq!(seconds.get(), 31);
    }

    /// An error is one of the fixed texts, whatever the body holds.
    #[test]
    fn index_errors_never_echo() {
        let secret = "s3cr3t";
        let deep = "- ".repeat(300);
        let rows = [
            format!("{secret}: ["),
            secret.to_string(),
            format!("{{\"{secret}\": }}"),
            json_of(&format!(r#""{secret}""#)),
            json_of(&format!(r#"{{"urls": "{secret}"}}"#)),
            json_of(&format!(r#"{{"name": "{secret}", "name": "{secret}"}}"#)),
            json_of(&format!("null, {secret}")),
            with(&format!("  - *{secret}\n")),
            with(&format!("  - {{home: *{secret}}}\n")),
            with(&format!("  - !{secret}!x a\n")),
            with(&format!("  - \"\\{secret}\"\n")),
            with(&format!("  - {{version: 1.10, name: {secret}}}\n")),
            with(&format!("  - {{{secret}: 1, {secret}: 2}}\n")),
            with(&format!("  - {secret}\n")),
            with(&format!("  - {{name: {secret}\n  - ]\n")),
            with(&format!("  - x: &{secret} a\n    version: *{secret}\n")),
            with(&format!("  - {secret}: {deep}{secret}\n")),
            with(&format!("  - {secret}:\n    {deep}{secret}\n")),
            with(&format!("  - \"{secret}{}\"\n", " ".repeat(300 * 1024))),
        ];
        let fixed = [
            NOT_AN_INDEX,
            DUPLICATE_KEY,
            NUMBER,
            ALIAS,
            TOO_DEEP,
            TOO_MANY,
            TOO_LARGE,
            TOO_SLOW,
        ];
        for text in rows {
            let e = parse(&text).expect_err(&text);
            let line = e.strip_prefix("index.yaml: invalid YAML at line ");
            assert!(
                fixed.contains(&e.as_str()) || line.is_some_and(|n| n.parse::<usize>().is_ok()),
                "{e}"
            );
        }
    }
}
