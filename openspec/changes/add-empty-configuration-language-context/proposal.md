# Select the 1C language context for empty configuration export

## Why

Native ibcmd can generate a Russian or English configuration from the same
empty Config table depending on the installation's SystemLanguage setting
(#777). The standalone exporter needs an explicit way to reproduce that choice.

## What changes

- Accept a caller-selected UTF-8 conf.cfg for the empty-configuration language.
- Preserve the existing language override and OS fallback.
- Verify full exported file trees for the supported languages on 8.3.27 and 8.5.1.
