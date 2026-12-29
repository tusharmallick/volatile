//! Zero-dependency RSS 2.0 and Atom feed parser with strict HTTP(S) link
//! validation, CDATA support, HTML entity decoding, and date shortening.

/// Parsed feed metadata and articles.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Feed {
    pub title: String,
    pub link: Option<String>,
    pub description: String,
    pub updated: Option<String>,
    pub items: Vec<FeedItem>,
}

/// Single RSS `<item>` or Atom `<entry>`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FeedItem {
    pub title: String,
    pub link: Option<String>,
    pub description: String,
    pub published_raw: Option<String>,
    pub published_short: Option<String>,
    pub author: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedError {
    EmptyInput,
    UnrecognizedFormat,
}

/// Strictly accepts only `https://` and `http://` URLs with a non-empty host.
pub fn is_valid_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.contains(char::is_whitespace) || trimmed.contains('\0') {
        return false;
    }
    let rest = if let Some(r) = trimmed.strip_prefix("https://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("HTTPS://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("HTTP://") {
        r
    } else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && !host.starts_with('.')
}

/// Parses an RSS 2.0 or Atom XML document into a [`Feed`].
pub fn parse_feed(xml: &str) -> Result<Feed, FeedError> {
    let trimmed = xml.trim();
    if trimmed.is_empty() {
        return Err(FeedError::EmptyInput);
    }
    if find_tag_block(trimmed, "rss").is_some() || find_tag_block(trimmed, "channel").is_some() {
        Ok(parse_rss(trimmed))
    } else if find_tag_block(trimmed, "feed").is_some() {
        Ok(parse_atom(trimmed))
    } else {
        Err(FeedError::UnrecognizedFormat)
    }
}

fn parse_rss(xml: &str) -> Feed {
    let channel = find_tag_block(xml, "channel")
        .map(|(_, body)| body)
        .unwrap_or(xml);
    // Strip <item> blocks temporarily when extracting channel-level metadata.
    let mut meta_xml = String::with_capacity(channel.len());
    let mut cursor = channel;
    let mut items = Vec::new();
    while let Some((start, end, body)) = find_next_tag_block(cursor, "item") {
        meta_xml.push_str(&cursor[..start]);
        let title = clean_text(&extract_tag_text(body, "title").unwrap_or_default());
        let link = extract_tag_text(body, "link")
            .map(|s| decode_entities(s.trim()))
            .filter(|u| is_valid_http_url(u));
        let desc = clean_text(
            &extract_tag_text(body, "description")
                .or_else(|| extract_tag_text(body, "content:encoded"))
                .unwrap_or_default(),
        );
        let pub_raw = extract_tag_text(body, "pubDate").map(|s| decode_entities(s.trim()));
        let pub_short = pub_raw.as_deref().map(shorten_date);
        let author = extract_tag_text(body, "author")
            .or_else(|| extract_tag_text(body, "dc:creator"))
            .map(|s| clean_text(&s))
            .filter(|s| !s.is_empty());
        if !title.is_empty() || link.is_some() {
            items.push(FeedItem {
                title,
                link,
                description: desc,
                published_raw: pub_raw,
                published_short: pub_short,
                author,
            });
        }
        cursor = &cursor[end..];
    }
    meta_xml.push_str(cursor);

    let title = clean_text(&extract_tag_text(&meta_xml, "title").unwrap_or_default());
    let link = extract_tag_text(&meta_xml, "link")
        .map(|s| decode_entities(s.trim()))
        .filter(|u| is_valid_http_url(u));
    let description = clean_text(&extract_tag_text(&meta_xml, "description").unwrap_or_default());
    let updated = extract_tag_text(&meta_xml, "lastBuildDate")
        .or_else(|| extract_tag_text(&meta_xml, "pubDate"))
        .map(|s| shorten_date(&decode_entities(s.trim())));

    Feed {
        title,
        link,
        description,
        updated,
        items,
    }
}

fn parse_atom(xml: &str) -> Feed {
    let feed_body = find_tag_block(xml, "feed")
        .map(|(_, body)| body)
        .unwrap_or(xml);
    let mut meta_xml = String::with_capacity(feed_body.len());
    let mut cursor = feed_body;
    let mut items = Vec::new();
    while let Some((start, end, body)) = find_next_tag_block(cursor, "entry") {
        meta_xml.push_str(&cursor[..start]);
        let title = clean_text(&extract_tag_text(body, "title").unwrap_or_default());
        let link = extract_atom_link(body).filter(|u| is_valid_http_url(u));
        let desc = clean_text(
            &extract_tag_text(body, "summary")
                .or_else(|| extract_tag_text(body, "content"))
                .unwrap_or_default(),
        );
        let pub_raw = extract_tag_text(body, "published")
            .or_else(|| extract_tag_text(body, "updated"))
            .map(|s| decode_entities(s.trim()));
        let pub_short = pub_raw.as_deref().map(shorten_date);
        let author = find_tag_block(body, "author")
            .and_then(|(_, ab)| extract_tag_text(ab, "name"))
            .map(|s| clean_text(&s))
            .filter(|s| !s.is_empty());
        if !title.is_empty() || link.is_some() {
            items.push(FeedItem {
                title,
                link,
                description: desc,
                published_raw: pub_raw,
                published_short: pub_short,
                author,
            });
        }
        cursor = &cursor[end..];
    }
    meta_xml.push_str(cursor);

    let title = clean_text(&extract_tag_text(&meta_xml, "title").unwrap_or_default());
    let link = extract_atom_link(&meta_xml).filter(|u| is_valid_http_url(u));
    let description = clean_text(
        &extract_tag_text(&meta_xml, "subtitle")
            .or_else(|| extract_tag_text(&meta_xml, "tagline"))
            .unwrap_or_default(),
    );
    let updated =
        extract_tag_text(&meta_xml, "updated").map(|s| shorten_date(&decode_entities(s.trim())));

    Feed {
        title,
        link,
        description,
        updated,
        items,
    }
}

fn find_tag_block<'a>(xml: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    find_next_tag_block(xml, tag).map(|(s, e, body)| (&xml[s..e], body))
}

fn find_next_tag_block<'a>(xml: &'a str, tag: &str) -> Option<(usize, usize, &'a str)> {
    let needle = format!("<{tag}");
    let mut search_from = 0;
    while let Some(rel) = xml[search_from..].find(&needle) {
        let start = search_from + rel;
        let after = start + needle.len();
        let next_ch = xml[after..].chars().next()?;
        if !matches!(next_ch, '>' | ' ' | '\t' | '\r' | '\n' | '/') {
            search_from = after;
            continue;
        }
        let open_end = xml[after..].find('>')? + after;
        let open_slice = &xml[after..open_end];
        if open_slice.trim_end().ends_with('/') {
            return Some((start, open_end + 1, ""));
        }
        let body_start = open_end + 1;
        let close_tag = format!("</{tag}>");
        let close_pos = find_closing_outside_cdata(&xml[body_start..], &close_tag)?;
        let body_end = body_start + close_pos;
        return Some((
            start,
            body_end + close_tag.len(),
            &xml[body_start..body_end],
        ));
    }
    None
}

fn find_closing_outside_cdata(hay: &str, close_tag: &str) -> Option<usize> {
    let mut i = 0;
    while i < hay.len() {
        if hay[i..].starts_with("<![CDATA[") {
            let end_rel = hay[i + 9..].find("]]>")?;
            i += 9 + end_rel + 3;
            continue;
        }
        if hay[i..].starts_with(close_tag) {
            return Some(i);
        }
        let ch = hay[i..].chars().next()?;
        i += ch.len_utf8();
    }
    None
}

fn extract_tag_text(xml: &str, tag: &str) -> Option<String> {
    let (_, _, body) = find_next_tag_block(xml, tag)?;
    Some(strip_cdata(body).to_string())
}

fn extract_atom_link(xml: &str) -> Option<String> {
    let mut cursor = xml;
    let mut fallback: Option<String> = None;
    while let Some(rel) = cursor.find("<link") {
        let after = rel + 5;
        let next_ch = cursor[after..].chars().next()?;
        if !matches!(next_ch, ' ' | '\t' | '\r' | '\n' | '>' | '/') {
            cursor = &cursor[after..];
            continue;
        }
        let end = cursor[after..].find('>')? + after;
        let attrs = &cursor[after..end];
        if let Some(href) = extract_attr(attrs, "href") {
            let decoded = decode_entities(&href);
            let rel_attr = extract_attr(attrs, "rel").unwrap_or_else(|| "alternate".to_string());
            if rel_attr == "alternate" && is_valid_http_url(&decoded) {
                return Some(decoded);
            }
            if fallback.is_none() && is_valid_http_url(&decoded) {
                fallback = Some(decoded);
            }
        }
        cursor = &cursor[end + 1..];
    }
    fallback
}

fn extract_attr(attrs: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=");
    let pos = attrs.find(&needle)?;
    let rest = attrs[pos + needle.len()..].trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let val_start = 1;
    let val_end = rest[val_start..].find(quote)? + val_start;
    Some(rest[val_start..val_end].to_string())
}

fn strip_cdata(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("<![CDATA[") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 9..];
        if let Some(end) = after.find("]]>") {
            out.push_str(&after[..end]);
            rest = &after[end + 3..];
        } else {
            out.push_str(after);
            return out;
        }
    }
    out.push_str(rest);
    out
}

/// Decodes common named and numeric HTML/XML entities.
pub fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(semi) = input[i + 1..].find(';')
            && semi <= 12
        {
            let ent = &input[i + 1..i + 1 + semi];
            let decoded = match ent {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" => Some("'".to_string()),
                "nbsp" => Some(" ".to_string()),
                "ndash" => Some("–".to_string()),
                "mdash" => Some("—".to_string()),
                "hellip" => Some("…".to_string()),
                "lsquo" => Some("‘".to_string()),
                "rsquo" => Some("’".to_string()),
                "ldquo" => Some("“".to_string()),
                "rdquo" => Some("”".to_string()),
                s if s.starts_with("#x") || s.starts_with("#X") => u32::from_str_radix(&s[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                s if s.starts_with('#') => s[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                _ => None,
            };
            if let Some(d) = decoded {
                out.push_str(&d);
                i += semi + 2;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn clean_text(raw: &str) -> String {
    let decoded = decode_entities(&strip_cdata(raw));
    let mut no_tags = String::with_capacity(decoded.len());
    let mut in_tag = false;
    for ch in decoded.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                no_tags.push(' ');
            }
            _ if !in_tag => no_tags.push(ch),
            _ => {}
        }
    }
    // Collapse whitespace.
    no_tags.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Shortens RFC 822 (`"Tue, 29 Dec 2026 14:30:00 GMT"`) or ISO 8601
/// (`"2026-12-29T14:30:00Z"`) timestamps into compact display dates (`"29 Dec"`).
pub fn shorten_date(raw: &str) -> String {
    let s = raw.trim();
    // ISO 8601: YYYY-MM-DD...
    if s.len() >= 10
        && s.as_bytes()[4] == b'-'
        && s.as_bytes()[7] == b'-'
        && let (Ok(month), Ok(day)) = (s[5..7].parse::<usize>(), s[8..10].parse::<u32>())
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
    {
        return format!("{day} {}", short_month(month));
    }
    // RFC 822: [Day,] DD Mon YYYY ...
    let stripped = s.split(',').nth(1).unwrap_or(s).trim();
    let parts: Vec<&str> = stripped.split_whitespace().collect();
    if parts.len() >= 2
        && let Ok(day) = parts[0].parse::<u32>()
        && (1..=31).contains(&day)
        && parts[1].len() >= 3
    {
        return format!("{day} {}", &parts[1][..3]);
    }
    s.chars().take(12).collect()
}

fn short_month(m: usize) -> &'static str {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    MONTHS[m - 1]
}
