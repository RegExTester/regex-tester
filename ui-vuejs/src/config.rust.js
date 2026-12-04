const apiBase = import.meta.env.VITE_API_RUST

export const CONFIG_RUST = {
  DEFAULT_OPTIONS: 1 | 2, // IgnoreCase | Multiline
  DOCS_URL: 'https://docs.rs/regex/latest/regex/#syntax',
  REGEX_OPTIONS: {
    IgnoreCase:              { Value: 1 << 0,  Name: 'Ignore Case' },
    Multiline:               { Value: 1 << 1,  Name: 'Multiline' },
    Singleline:              { Value: 1 << 4,  Name: 'Singleline' },
    IgnorePatternWhitespace: { Value: 1 << 5,  Name: 'Ignore Pattern Whitespace' },
    ShowCaptures:            { Value: 1 << 15, Name: 'Show Captures' },
    Ascii:                   { Value: 1 << 17, Name: 'Ascii' },
    SwapGreed:               { Value: 1 << 22, Name: 'Swap Greed' },
    Crlf:                    { Value: 1 << 23, Name: 'CRLF' },
    Octal:                   { Value: 1 << 24, Name: 'Octal' },
  },
  API: {
    REGEX:        apiBase + '/api/regex',
    CAPABILITIES: apiBase + '/api/capabilities',
  },
}
