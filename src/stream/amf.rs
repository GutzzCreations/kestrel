//! AMF0, the format of commands in RTMP.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Bool(bool),
    Text(String),
    Object(Vec<(String, Value)>),
    Null,
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Self::Number(v)
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Self::Text(v.into())
    }
}

/// Builds an object from pairs.
pub fn object(pairs: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

impl Value {
    pub fn number(&self) -> Option<f64> {
        if let Self::Number(n) = self { Some(*n) } else { None }
    }
    pub fn text(&self) -> Option<&str> {
        if let Self::Text(t) = self { Some(t) } else { None }
    }
    /// A member of an object.
    pub fn get(&self, name: &str) -> Option<&Value> {
        if let Self::Object(o) = self { o.iter().find(|(k, _)| k == name).map(|(_, v)| v) } else { None }
    }

    pub fn write(&self, b: &mut Vec<u8>) {
        match self {
            Self::Number(n) => {
                b.push(0);
                b.extend(n.to_be_bytes());
            }
            Self::Bool(v) => b.extend([1, *v as u8]),
            Self::Text(t) => {
                b.push(2);
                name(t, b);
            }
            Self::Object(o) => {
                b.push(3);
                for (k, v) in o {
                    name(k, b);
                    v.write(b);
                }
                b.extend([0, 0, 9]);
            }
            Self::Null => b.push(5),
        }
    }
}

fn name(t: &str, b: &mut Vec<u8>) {
    // The length has 16 bits.
    let mut n = t.len().min(65_535);
    while !t.is_char_boundary(n) {
        n -= 1;
    }
    b.extend((n as u16).to_be_bytes());
    b.extend(&t.as_bytes()[..n]);
}

pub fn encode(values: &[Value]) -> Vec<u8> {
    let mut b = Vec::new();
    values.iter().for_each(|v| v.write(&mut b));
    b
}

/// Reads as many values as make sense. What a server sends is never trusted.
pub fn decode(mut data: &[u8]) -> Vec<Value> {
    let mut out = Vec::new();
    while !data.is_empty() {
        match value(&mut data, 0) {
            Some(v) => out.push(v),
            None => break,
        }
    }
    out
}

fn take<'a>(d: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (a, b) = d.split_at_checked(n)?;
    *d = b;
    Some(a)
}

fn text(d: &mut &[u8]) -> Option<String> {
    let n = u16::from_be_bytes(take(d, 2)?.try_into().ok()?);
    Some(String::from_utf8_lossy(take(d, n as usize)?).into_owned())
}

fn value(d: &mut &[u8], depth: u32) -> Option<Value> {
    if depth > 16 {
        return None;
    }
    Some(match take(d, 1)?[0] {
        0 => Value::Number(f64::from_be_bytes(take(d, 8)?.try_into().ok()?)),
        1 => Value::Bool(take(d, 1)?[0] != 0),
        2 => Value::Text(text(d)?),
        kind @ (3 | 8) => {
            if kind == 8 {
                take(d, 4)?;
            }
            let mut o = Vec::new();
            loop {
                let k = text(d)?;
                if k.is_empty() && d.first() == Some(&9) {
                    take(d, 1)?;
                    break Value::Object(o);
                }
                o.push((k, value(d, depth + 1)?));
            }
        }
        5 | 6 => Value::Null,
        10 => {
            let n = u32::from_be_bytes(take(d, 4)?.try_into().ok()?);
            let list = (0..n).map(|i| Some((i.to_string(), value(d, depth + 1)?)));
            Value::Object(list.collect::<Option<_>>()?)
        }
        11 => {
            let n = f64::from_be_bytes(take(d, 8)?.try_into().ok()?);
            take(d, 2)?;
            Value::Number(n)
        }
        12 => {
            let n = u32::from_be_bytes(take(d, 4)?.try_into().ok()?);
            Value::Text(String::from_utf8_lossy(take(d, n as usize)?).into_owned())
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_survive_and_junk_does_not_hurt() {
        let v = vec![
            "connect".into(),
            1.0.into(),
            object([("app", "live".into()), ("ok", Value::Bool(true)), ("in", object([("x", Value::Null)]))]),
        ];
        let b = encode(&v);
        assert_eq!(decode(&b), v);
        for n in 0..b.len() {
            decode(&b[..n]);
        }
        // An array that claims to be endless, and objects nested without end.
        decode(&[10, 255, 255, 255, 255, 5]);
        decode(&[3, 0, 1, b'a'].repeat(1000));
    }
}
