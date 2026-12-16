# TIU Audio Player: documentation

**English** · [Deutsch](../README.md)

TIU Audio Player plays music through a model of a vinyl record (optional) and of a tube amplifier. This documentation mainly describes the **simulated signal path**: what is calculated, with which formulas and values, what was measured and what is deliberately missing.

| Page | Contents |
|---|---|
| [1  Signal path](01-signal-path.md) | The core: every stage from input to speaker, with formulas, parameters and measurements |
| [2  Research and sources](02-research.md) | The studies the project rests on, and which part of the model belongs to which finding |
| [3  Usage](03-usage.md) | Window, record and tube, tabs, controls, listening test |
| [4  Sound presets](04-presets.md) | Tube, vinyl and overall presets, own presets, file format |
| [5  Technology and tests](05-technology.md) | Architecture, building, command-line tool, test coverage |
| [6  Limits and outlook](06-limits.md) | What is wrong or missing |
| [7  Vinyl chain](07-vinyl.md) | The record in front of the tube: mastering, groove, cartridge, disturbances, usage, limits |

**The honest state up front:** the model is a prototype. Many component values are estimates from typical data-sheet values and have not been checked against measurements of real devices. The tests check that the model does what the formulas say, not that it sounds exactly like a particular amplifier. The presets approximate design types; they are not copies of specific devices.

The interface names used here are those of the English interface.
