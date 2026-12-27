# Store command reference values before name resolution

## Why

CommonCommand currently needs a reference index while reading a picture or group.
A projected name can change and multiple physical forms can project to the same
name. #1469 prepares the value boundary for the row migration in #1466.

## What changes

- Add typed, independently readable and writable picture and command group values.
- Record the field inventory and separate structural checks, link checks and
  presentation. Keep existing row and projection entry points compatible.
