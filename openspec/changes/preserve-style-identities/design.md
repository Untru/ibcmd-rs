# Design
Keep the code, palette index or StyleItem UUID in the typed value. Use the
existing vocabulary for built-ins and the completed index for UUID targets.
A string placeholder would make a renamed object indistinguishable from a
built-in and could redirect the next write. The command descriptor route
allows a single decode before projection. Preserve profile restrictions and
reject unknown values. Leave forms, pictures and Style unchanged.
