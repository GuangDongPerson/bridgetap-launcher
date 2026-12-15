# Launcher switch controls

All switches in the launcher renderer use `assets/renderer/scripts/ui/switch-control.js`.

```js
import { createSwitchControl, setSwitchState } from './switch-control.js';

control.append(createSwitchControl(value, (next) => save(next)));
```

The shared factory owns three things that must not be duplicated:

1. `role="switch"` accessibility metadata;
2. `aria-checked` state, which is the transition trigger;
3. the `.switch__knob` element.

The shared `.switch` and `.switch__knob` CSS in `styles/components.css` owns the track-colour and
knob-translation transitions. Callers must keep the live node in place when a write succeeds; only a
failed or rejected write should repaint the surrounding view from persisted state.

This mechanism covers both switch sources without per-field wiring:

- Hard-coded launcher switches call `createSwitchControl` directly.
- Plugin-declared settings have `type: "switch"` and are rendered by
  `settingsView.renderModSettings`, which calls the same factory for every field it receives.

The `every_switch_is_built_by_the_shared_control` Rust test fails if renderer code introduces another
`switch__knob` / `role="switch"` implementation or if settings, plugin, or onboarding views bypass the
shared factory.
