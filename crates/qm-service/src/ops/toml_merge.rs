//! Edited values written into a TOML file in place, for QM Engine's tools: what is the same stays
//! as it was written, a changed value keeps the comments round it, and entries of a list keep
//! theirs wherever they move.

use toml_edit::{Array, ArrayOfTables, Decor, InlineTable, Item, Table, TableLike, Value};

/// How a tool writes what is new.
pub(crate) struct Style {
    pub num: fn(f64) -> Value,
    /// New keys go in this order, any other after them.
    pub order: &'static [&'static str],
}

pub(crate) const PLAIN: Style = Style {
    num: whole,
    order: &[],
};

/// A number as a person writes it: whole ones without a point.
pub(crate) fn whole(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Value::from(v as i64)
    } else {
        Value::from(v)
    }
}

/// A value written anew, on one line.
pub(crate) fn edit_value(v: &toml::Value, s: &Style) -> Value {
    match v {
        toml::Value::String(x) => Value::from(x.as_str()),
        toml::Value::Integer(i) => Value::from(*i),
        toml::Value::Float(f) => (s.num)(*f),
        toml::Value::Boolean(b) => Value::from(*b),
        toml::Value::Datetime(d) => Value::from(d.to_string().as_str()),
        toml::Value::Array(a) => {
            let mut out = Array::new();
            for x in a {
                out.push(edit_value(x, s));
            }
            Value::Array(out)
        }
        toml::Value::Table(t) => {
            let mut out = InlineTable::new();
            for (k, x) in ordered(t, s) {
                out.insert(k, edit_value(x, s));
            }
            Value::InlineTable(out)
        }
    }
}

fn ordered<'a>(t: &'a toml::Table, s: &Style) -> Vec<(&'a String, &'a toml::Value)> {
    let mut out: Vec<(&String, &toml::Value)> = t.iter().collect();
    out.sort_by_key(|(k, _)| s.order.iter().position(|o| o == k).unwrap_or(s.order.len()));
    out
}

/// The same value, a whole float and an integer alike.
fn same(a: &toml::Value, b: &toml::Value) -> bool {
    use toml::Value::*;
    match (a, b) {
        (Integer(x), Float(y)) | (Float(y), Integer(x)) => (*x as f64 - y).abs() < 1e-9,
        (Float(x), Float(y)) => (x - y).abs() < 1e-9,
        (Array(x), Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Table(x), Table(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

pub(crate) fn read_value(v: &Value) -> Option<toml::Value> {
    // Comments before a value stand on lines of their own, which `v = ` can't take.
    let mut bare = v.clone();
    bare.decor_mut().clear();
    toml::from_str::<toml::Table>(&format!("v = {bare}"))
        .ok()
        .and_then(|mut t| t.remove("v"))
}

/// A key's value replaced where it stands: `insert` over an old key takes the comment above it along.
pub(crate) fn put_item(t: &mut dyn TableLike, k: &str, mut new: Item) {
    let Some(old) = t.get_mut(k) else {
        t.insert(k, new);
        return;
    };
    if let (Some(was), Some(now)) = (old.as_value(), new.as_value_mut()) {
        *now.decor_mut() = was.decor().clone();
    }
    *old = new;
}

/// Sets `k`, whichever way the file writes it: a value, a `[table]` or `[[tables]]`.
pub(crate) fn set_item(t: &mut dyn TableLike, k: &str, v: &toml::Value, s: &Style) {
    match (t.get_mut(k), v) {
        (Some(Item::Table(sub)), toml::Value::Table(new)) => merge_table(sub, new, s),
        (Some(Item::ArrayOfTables(a)), toml::Value::Array(rows))
            if !rows.is_empty() && rows.iter().all(toml::Value::is_table) =>
        {
            let old = a
                .iter()
                .map(|t| read_value(&Value::InlineTable(t.clone().into_inline_table())))
                .collect();
            let items: Vec<(Option<usize>, toml::Table)> = pair(old, rows)
                .into_iter()
                .zip(rows)
                .filter_map(|(was, row)| Some((was, row.as_table()?.clone())))
                .collect();
            merge_headed(a, &items, s);
        }
        (Some(Item::Value(old)), v) => merge_value(old, v, s),
        _ => {
            t.insert(k, Item::Value(edit_value(v, s)));
        }
    }
}

pub(crate) fn merge_value(old: &mut Value, new: &toml::Value, s: &Style) {
    if read_value(old).is_some_and(|o| same(&o, new)) {
        return;
    }
    match (&mut *old, new) {
        (Value::InlineTable(t), toml::Value::Table(new)) => merge_inline(t, new, s),
        (Value::Array(a), toml::Value::Array(new)) if !a.is_empty() && !new.is_empty() => {
            let was = pair(a.iter().map(read_value).collect(), new);
            let items: Vec<(Option<usize>, toml::Value)> =
                was.into_iter().zip(new.iter().cloned()).collect();
            merge_array(a, &items, s);
        }
        _ => {
            let decor = old.decor().clone();
            *old = edit_value(new, s);
            *old.decor_mut() = decor;
        }
    }
}

/// An inline table made to hold `new`: keys it no longer has taken out, changed ones set in
/// their place, new ones added at the end.
fn merge_inline(t: &mut InlineTable, new: &toml::Table, s: &Style) {
    let before = t.len();
    t.retain(|k, _| new.contains_key(k));
    let mut reshaped = t.len() != before;
    for (k, v) in ordered(new, s) {
        match t.get_mut(k) {
            Some(old) => merge_value(old, v, s),
            None => {
                t.insert(k, edit_value(v, s));
                reshaped = true;
            }
        }
    }
    // Spaced as the rest of the file writes them, unless comments stand between the keys.
    let noted = |d: &Decor| {
        [d.prefix(), d.suffix()]
            .iter()
            .any(|r| r.and_then(|r| r.as_str()).is_some_and(|r| r.contains('#')))
    };
    let comments = t.trailing().as_str().is_some_and(|r| r.contains('#'))
        || t.iter()
            .any(|(k, v)| noted(v.decor()) || t.key(k).is_some_and(|k| noted(k.leaf_decor())));
    if reshaped && !comments {
        t.fmt();
    }
}

/// The same for a table with a header of its own.
pub(crate) fn merge_table(t: &mut Table, new: &toml::Table, s: &Style) {
    t.retain(|k, _| new.contains_key(k));
    for (k, v) in ordered(new, s) {
        set_item(t, k, v, s);
    }
}

/// Which old entry each new one was: an equal one, else one of the same `id` or `name`, else one
/// with half its keys the same, else the one at its place.
fn pair(old: Vec<Option<toml::Value>>, new: &[toml::Value]) -> Vec<Option<usize>> {
    fn named(v: &toml::Value) -> Option<&str> {
        ["id", "name"].iter().find_map(|k| v.get(k)?.as_str())
    }
    fn alike(a: &toml::Value, b: &toml::Value) -> bool {
        let (Some(a), Some(b)) = (a.as_table(), b.as_table()) else {
            return false;
        };
        let kept = a
            .iter()
            .filter(|(k, v)| b.get(*k).is_some_and(|w| same(v, w)))
            .count();
        kept > 0 && kept * 2 >= a.len().max(b.len())
    }
    let ways: [fn(&toml::Value, &toml::Value, bool) -> bool; 4] = [
        |o, n, _| same(o, n),
        |o, n, _| named(o).is_some() && named(o) == named(n),
        |o, n, _| alike(o, n),
        |_, _, at_its_place| at_its_place,
    ];
    let mut taken = vec![false; old.len()];
    let mut out = vec![None; new.len()];
    for way in ways {
        for (n, (v, was)) in new.iter().zip(&mut out).enumerate() {
            if was.is_some() {
                continue;
            }
            *was = old
                .iter()
                .enumerate()
                .position(|(i, o)| !taken[i] && o.as_ref().is_some_and(|o| way(o, v, i == n)));
            if let Some(i) = *was {
                taken[i] = true;
            }
        }
    }
    out
}

/// A list made to hold `items`, in order: which old entry each was, and what it holds now.
pub(crate) fn merge_array(arr: &mut Array, items: &[(Option<usize>, toml::Value)], s: &Style) {
    // A comment after an entry's comma is about that entry, though it is kept with the next one.
    fn split(text: &str) -> (String, String) {
        let (a, b) = text.split_at(text.find('\n').unwrap_or(0));
        (a.to_string(), b.to_string())
    }
    fn join(comment: &str, rest: &str) -> String {
        let line = if comment.contains('#') && !rest.contains('\n') {
            "\n"
        } else {
            ""
        };
        format!("{comment}{line}{rest}")
    }
    let mut old: Vec<Value> = arr.iter().cloned().collect();
    let mut end = arr.trailing().as_str().unwrap_or("").to_string();
    if let Some(last) = old.last_mut().filter(|_| !arr.trailing_comma()) {
        let own = last.decor().suffix().and_then(|r| r.as_str()).unwrap_or("");
        end = format!("{own}{end}");
        last.decor_mut().set_suffix("");
    }
    let mut above = Vec::new();
    let mut beside = Vec::new();
    for v in &old {
        let (a, b) = split(v.decor().prefix().and_then(|r| r.as_str()).unwrap_or(""));
        beside.push(a);
        above.push(b);
    }
    let (a, close) = split(&end);
    beside.push(a);
    let lines = close.contains('\n') || above.iter().any(|a| a.contains('\n'));
    let fresh = match above.iter().find_map(|a| a.rfind('\n').map(|n| &a[n..])) {
        Some(indent) => indent.to_string(),
        None if lines => "\n  ".to_string(),
        None => " ".to_string(),
    };
    let mut out = Array::new();
    let mut comment = beside[0].clone();
    for (was, new) in items {
        let was = was.filter(|i| *i < old.len());
        let mut v = match was {
            Some(i) => {
                let mut v = old[i].clone();
                merge_value(&mut v, new, s);
                v
            }
            None => edit_value(new, s),
        };
        let lead = was.map_or(fresh.as_str(), |i| above[i].as_str());
        v.decor_mut().set_prefix(join(&comment, lead));
        comment = was.map_or(String::new(), |i| beside[i + 1].clone());
        out.push_formatted(v);
    }
    out.set_trailing(join(&comment, &close));
    out.set_trailing_comma(arr.trailing_comma());
    let as_it_was =
        items.len() == old.len() && items.iter().enumerate().all(|(n, (i, _))| *i == Some(n));
    if !lines && !as_it_was {
        out.fmt();
    }
    *out.decor_mut() = arr.decor().clone();
    *arr = out;
}

/// The same for a list written as `[[...]]`.
pub(crate) fn merge_headed(
    a: &mut ArrayOfTables,
    items: &[(Option<usize>, toml::Table)],
    s: &Style,
) {
    // The file writes tables in the order of their places: each takes the next of the old places,
    // and any more the last, so all stay under the same entry.
    let mut places: Vec<isize> = Vec::new();
    for t in a.iter_mut() {
        each_table(t, &mut |t| places.extend(t.position()));
    }
    places.sort_unstable();
    let old: Vec<Table> = a.iter().cloned().collect();
    let mut out = ArrayOfTables::new();
    let mut n = 0;
    for (was, new) in items {
        let mut t = was.and_then(|i| old.get(i).cloned()).unwrap_or_default();
        merge_table(&mut t, new, s);
        each_table(&mut t, &mut |t| {
            t.set_position(places.get(n).or(places.last()).copied());
            n += 1;
        });
        out.push(t);
    }
    *a = out;
}

/// `t` and every table with a header below it.
fn each_table(t: &mut Table, f: &mut dyn FnMut(&mut Table)) {
    f(t);
    for (_, item) in t.iter_mut() {
        match item {
            Item::Table(sub) => each_table(sub, f),
            Item::ArrayOfTables(a) => a.iter_mut().for_each(|sub| each_table(sub, f)),
            _ => {}
        }
    }
}

/// The comments a file opens with, which are the file's and not its first table's, and the rest:
/// the `#:schema` line, and all above the last blank line before the first table or key.
pub(crate) fn split_head(text: &str) -> (&str, &str) {
    let (mut end, mut at) = (0, 0);
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if !t.is_empty() && !t.starts_with('#') {
            return text.split_at(end);
        }
        at += line.len();
        if t.is_empty() || t.starts_with("#:") {
            end = at;
        }
    }
    (text, "")
}

/// The file again, from its opening comments and the rest of it as it is now.
pub(crate) fn with_head(head: &str, rest: &str) -> String {
    let rest = rest.trim_start_matches('\n');
    let last = head.lines().last().unwrap_or("").trim();
    let gap = if rest.is_empty() || last.is_empty() || last.starts_with("#:") {
        ""
    } else if head.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{head}{gap}{rest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_put_over_another_keeps_the_comments_round_it() {
        let text = "# in step with mod.json\nversion = \"1.0.0\" # for now\n";
        let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
        let new = Item::Value(Value::from("1.1.0"));
        put_item(doc.as_table_mut(), "version", new);
        assert_eq!(doc.to_string(), text.replace("1.0.0", "1.1.0"));
    }
}
