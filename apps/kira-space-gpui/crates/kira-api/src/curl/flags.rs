//! Which curl flags feed the request, which change nothing and which would be lost silently.

#[derive(Clone, Copy)]
pub(super) enum Known {
    Request,
    Head,
    UploadFile,
    Get,
    Url,
    Data,
    DataRaw,
    DataBinary,
    DataUrlencode,
    Form,
    FormString,
    Header,
    UserAgent,
    Referer,
    Cookie,
    User,
    Oauth2Bearer,
    Json,
}

#[derive(Clone, Copy)]
pub(super) enum Flag {
    /// Takes a value unless `Head` or `Get`.
    Known(Known),
    /// Changes nothing about the request; the field says whether it takes a value.
    Ignored(bool),
    /// Would have changed the request, and a tab cannot hold it.
    Warned(bool),
}

impl Flag {
    pub(super) fn takes_value(self) -> bool {
        match self {
            Self::Known(known) => !matches!(known, Known::Head | Known::Get),
            Self::Ignored(value) | Self::Warned(value) => value,
        }
    }
}

/// Exact spelling only: the walk splits `=` and clusters first.
pub(super) fn lookup(token: &str) -> Option<Flag> {
    use Flag::{Ignored, Warned};
    let known = |id| Some(Flag::Known(id));
    match token {
        "-X" | "--request" => known(Known::Request),
        "-I" | "--head" => known(Known::Head),
        "-T" | "--upload-file" => known(Known::UploadFile),
        "-G" | "--get" => known(Known::Get),
        "--url" => known(Known::Url),
        "-H" | "--header" => known(Known::Header),
        "-A" | "--user-agent" => known(Known::UserAgent),
        "-e" | "--referer" => known(Known::Referer),
        "-b" | "--cookie" => known(Known::Cookie),
        "-u" | "--user" => known(Known::User),
        "--oauth2-bearer" => known(Known::Oauth2Bearer),
        "--json" => known(Known::Json),
        "-d" | "--data" | "--data-ascii" => known(Known::Data),
        "--data-raw" => known(Known::DataRaw),
        "--data-binary" => known(Known::DataBinary),
        "--data-urlencode" => known(Known::DataUrlencode),
        "-F" | "--form" => known(Known::Form),
        "--form-string" => known(Known::FormString),

        "-s"
        | "--silent"
        | "-S"
        | "--show-error"
        | "-v"
        | "--verbose"
        | "-i"
        | "--include"
        | "-O"
        | "--remote-name"
        | "--fail"
        | "-#"
        | "--progress-bar"
        | "-N"
        | "--no-buffer"
        | "--compressed"
        | "-L"
        | "--location"
        | "--http1.0"
        | "--http1.1"
        | "--http2"
        | "--http3"
        | "--retry-connrefused"
        | "--retry-all-errors"
        | "-4"
        | "--ipv4"
        | "-6"
        | "--ipv6" => Some(Ignored(false)),
        "-o" | "--output" | "-w" | "--write-out" | "--retry" | "--retry-delay"
        | "--retry-max-time" => Some(Ignored(true)),

        "-k" | "--insecure" | "--netrc" | "--netrc-optional" | "--anyauth" | "--digest"
        | "--ntlm" => Some(Warned(false)),
        "-x" | "--proxy" | "--cert" | "-E" | "--key" | "--cacert" | "--resolve" | "--interface"
        | "-c" | "--cookie-jar" | "--limit-rate" | "-m" | "--max-time" | "--connect-timeout"
        | "-K" | "--config" | "--proto" | "--proto-default" | "--proto-redir" | "--netrc-file" => {
            Some(Warned(true))
        }
        _ => None,
    }
}

/// `-sSL` as its flags, only when every one is known and takes no value.
pub(super) fn cluster(token: &str) -> Option<Vec<(String, Flag)>> {
    let chars = token
        .strip_prefix('-')
        .filter(|rest| !rest.starts_with('-'))?;
    if chars.chars().count() < 2 {
        return None;
    }
    chars
        .chars()
        .map(|c| {
            let token = format!("-{c}");
            let flag = lookup(&token).filter(|flag| !flag.takes_value())?;
            Some((token, flag))
        })
        .collect()
}
