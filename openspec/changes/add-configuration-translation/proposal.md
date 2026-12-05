# Add offline configuration translation

## Why

Teams keep interface translations and model terminology in existing external
translation projects. ibcmd-rs already accepts EDT projects and Designer XML,
but its conversion and CF/CFE workflows cannot apply those translations.
Milestone 0.12 starts with the translation contract and reference evidence
(#783).

## What changes

- Add an offline Rust translation engine shared by the CLI, build workflows
  and read-only clients.
- Accept an EDT project or Designer XML as the source. Apply the same external
  dictionaries and context rules to an equivalent configuration and its
  extensions in either format. Produce a translated tree in the input format
  or use it to build CF/CFE through existing routes.
- Support interface localization and, in a separate mode, model-language
  conversion starting with Russian to English. Interface localization covers
  translated metadata, managed forms, BSL resource strings, and measured
  MXL and data composition (СКД) properties. Model conversion updates
  scoped BSL symbols and supported metadata references together.
- Provide a deterministic preview with the selected translation and its
  provenance, unresolved entries, and conflicts. Publish only a complete
  result after validation.
- Use Language Tool as a reference on EDT. Verify the Designer XML route by
  comparing semantic values and references and by reading the rebuilt output
  with the 1C platform. The production binary and ordinary CI run without
  Language Tool, JARs, EDT, Java, or a translation subprocess.
