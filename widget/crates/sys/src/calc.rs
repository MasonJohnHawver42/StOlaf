//! Tiny calculator for the launcher: + - * / % ^ and parentheses.

pub fn eval(s: &str) -> Option<f64> {
    let s = s.trim().trim_start_matches('=');
    if !s.chars().any(|c| c.is_ascii_digit()) || !s.chars().any(|c| "+-*/%^(".contains(c)) {
        return None;
    }
    let toks: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    let mut i = 0;
    let v = expr(&toks, &mut i)?;
    (i == toks.len() && v.is_finite()).then_some(v)
}

fn expr(t: &[char], i: &mut usize) -> Option<f64> {
    let mut v = term(t, i)?;
    while *i < t.len() && (t[*i] == '+' || t[*i] == '-') {
        let op = t[*i];
        *i += 1;
        let r = term(t, i)?;
        v = if op == '+' { v + r } else { v - r };
    }
    Some(v)
}

fn term(t: &[char], i: &mut usize) -> Option<f64> {
    let mut v = power(t, i)?;
    while *i < t.len() && "*/%x".contains(t[*i]) {
        let op = t[*i];
        *i += 1;
        let r = power(t, i)?;
        v = match op { '/' => v / r, '%' => v % r, _ => v * r };
    }
    Some(v)
}

fn power(t: &[char], i: &mut usize) -> Option<f64> {
    let b = atom(t, i)?;
    if *i < t.len() && t[*i] == '^' {
        *i += 1;
        return Some(b.powf(power(t, i)?));
    }
    Some(b)
}

fn atom(t: &[char], i: &mut usize) -> Option<f64> {
    match t.get(*i)? {
        '-' => { *i += 1; Some(-atom(t, i)?) }
        '(' => {
            *i += 1;
            let v = expr(t, i)?;
            (t.get(*i)? == &')').then(|| { *i += 1; v })
        }
        _ => {
            let st = *i;
            while *i < t.len() && (t[*i].is_ascii_digit() || t[*i] == '.') { *i += 1; }
            t[st..*i].iter().collect::<String>().parse().ok()
        }
    }
}

pub fn fmt(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { format!("{:.6}", v).trim_end_matches('0').trim_end_matches('.').to_string() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn works() {
        assert_eq!(super::eval("2+3*4"), Some(14.0));
        assert_eq!(super::eval("(1+1)^3"), Some(8.0));
        assert_eq!(super::eval("firefox"), None);
        assert_eq!(super::fmt(0.5), "0.5");
    }
}
