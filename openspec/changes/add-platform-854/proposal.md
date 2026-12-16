# Support platform 8.5.4 and XML 2.22

## Why

#934 reports that the portable registry rejects 8.5.4.2072. The native file backend writes XML 2.22 and refuses to load a configuration in compatibility mode Version8_1.

## What changes

Add an experimental platform and XML profile. Check file creation, CF and XML routes and the first application of the legacy compatibility corpus with its compatibility mode raised to Version8_3_27.
