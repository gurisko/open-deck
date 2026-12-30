# Settings Tray

A persistent overlay, reachable from any scene, that gives quick access to core system settings — brightness, sound
volume, night mode, device restart, and Wi-Fi reconfiguration — without leaving the current scene or opening the web UI.
It also opens Settings, where the alarms are managed.

## User stories

### Reveal and dismiss the tray from anywhere

> As a user, I want to swipe down from the top edge to reveal a settings tray from any scene so that core controls are
> always one gesture away.

- Swiping down from the top edge reveals the tray on top of whatever scene is showing.
- A predominantly vertical upward swipe dismisses it; a horizontal drag across the controls does not. On the Deck only
  the main page takes the swipe, so a swipe in Settings never closes it by accident.
- The tray dismisses itself after 15 seconds without interaction, and after 10 minutes in the Deck's Settings, where
  setting an alarm takes longer.
- The tray retracts on its own if a full-screen screen takes over while it is open — for example when an alarm starts
  ringing — so it never sits on top of that screen.
- While the tray is sliding in or out it does not react to touch, so a late tap cannot trigger a control mid-animation.

### Adjust brightness and volume

> As a user, I want to adjust screen brightness and sound volume from the tray so that changes take effect immediately
> where I am.

- Brightness and volume are set with sliders. The value applies immediately and persists after the tray is dismissed.
- The values reflect the current system state when the tray opens, including changes made elsewhere (for example from
  the web UI) while the tray is open.
- While the user is dragging a slider, delayed feedback of earlier values never bounces it back.

### Toggle night mode

> As a user, I want to see and toggle night mode from the tray so that I can override the schedule on the spot.

- The tray shows whether night mode is currently on or off, and — when a schedule is configured — the time until the
  current state lasts.
- Tapping the toggle switches night mode immediately.

### Restart the device deliberately

> As a user, I want to restart the device from the tray, with a confirmation step, so that a stray tap can never reboot
> it.

- Restart lives in Settings › System. A tap asks first: "Restart the device?", with Cancel and Restart. The question
  stays while the Deck goes down, its button reading "Restarting…", and if the Deck does not restart it says why in the
  question until it is closed, with Restart there to try again.
- While a firmware upgrade is being applied the device declines the restart and says why, so an upgrade can never be
  corrupted by a manual reboot.

### See the device's address

> As a user, I want the tray to show the device's IP address so that I can reach its web UI from my phone without
> hunting for it.

- The tray shows the device's current IP address.
- When no address is available, the tray shows a placeholder rather than a stale or invented one.
- The tray also shows the hostname and a QR code that opens the web UI when scanned.

### Reconfigure Wi-Fi from the device

> As a user, I want to restart Wi-Fi setup from the tray so that I can re-home the device onto a new network without the
> web UI.

- Reconfigure Wi-Fi lives in Settings › Network, beside the network's details. A tap starts setup with no question. A
  Deck on its Wi-Fi network closes the tray onto the setup screen at once and stays online until another network is
  joined; an offline Deck says "Starting Wi-Fi setup…" until its setup network is up, then closes the tray onto the
  setup screen, and says when setup did not start.
- The tray shows the connection status: the connected network and signal strength, or that the Ethernet cable carries
  the connection.

### Join or forget a saved Wi-Fi network from the Deck

> As a user, I want to see the Wi-Fi networks my Deck remembers, switch to one, or forget one, so that it stops joining
> a network I no longer use.

- Settings › Network lists the saved networks beside the network's details, the one the Deck is set to join first at the
  top, marked "Connected" while the Deck is on it. Four show at a time, with arrows for more.
- A tap on a network joins it with its saved password, and the tray stays on the Network page: the card reads Joining
  that network at once, Stop joining under it takes the Deck back to the network it was on, a tap on another network
  joins that one instead, and the card then shows the network connected, or Couldn't join it for a few seconds before
  the network the Deck went back to. Nothing takes over the screen; a tray closed mid-join leaves the join running. A
  tap on the network the Deck is on does nothing.
- Each network's trash button asks before forgetting it. Forgetting the network the Deck is on says that the Deck will
  leave it and look for another saved one.
- A Deck that remembers no network shows the details alone, as before.

### Manage alarms from the Deck

> As a user, I want to see, switch, add, change and delete my alarms on the Deck itself so that I do not need the web UI
> or my phone to set tomorrow's alarm.

- The tray's main page shows when the next alarm rings; its Alarms tile and the Settings button open the alarm list.
- The list shows every alarm with its time in the user's 12- or 24-hour format, its days from the user's first day of
  the week, when it rings next, and a switch; four alarms show at a time, with arrows for more.
- A switch turns an alarm on or off at once; if the device refuses, the switch flips back and the row says why, such as
  "Couldn't set it to ring" or "Took too long".
- A snoozed alarm says so: "Snoozed · in 4m".
- "Add alarm" and a tap on an alarm open the editor: the hour and the minute on two wheels, each with arrows, and the
  days as chips. Beside the editor's title, a line says how long until the alarm rings, right across a clock change too.
- Saving an alarm that was off turns it on, as a time set for an alarm is one it is meant to ring at. A new alarm takes
  the web UI's default sound and snooze; a changed one keeps its name, sound and snooze.
- Closing the editor once anything was touched asks before dropping the changes, even if they were changed back;
  deleting an alarm asks first. The tray timing out, or closing for a ringing alarm, drops the changes and leaves the
  alarm as it was stored.
- A save or a delete the device refuses keeps the editor and its changes, and says why: the change was not stored, the
  alarm could not be set to ring, or the device took too long to answer.
- A new alarm the tray said took too long to add never rings: if the device adds it late after all, the tray deletes it,
  and saving again leaves one alarm.
- Changes made in the web UI while the tray is open show at once in the list. An open editor keeps what is on its
  wheels, so nothing moves under the finger; saving over a change to its time or days made in the web UI meanwhile asks
  first: "Save anyway?"

### Manage scenes from the Deck

> As a user, I want to switch, reorder, lay out and delete my scenes on the Deck itself so that I do not need the web UI
> to change what the screen shows.

- Settings › Scenes lists every scene in its cycling order, five at a time with arrows for more, each with its widgets
  and a switch; the page opens on the scene on screen.
- A switch turns a scene on or off at once, the last one on included, which leaves the screen showing the logo alone. If
  the device refuses, the switch flips back and the row says why: the Deck is busy, it runs as many widgets as it can,
  or the switch did not turn.
- Reorder lets the owner pick a scene and move it up, down, to the top or to the bottom.
- "New scene" and a tap on a scene open the editor: the Deck's screen drawn large with its slot grid, a + on each free
  slot, and arrows that move the tapped widget a slot at a time. A + opens a picker of the installed widgets, greying
  those with no room there; a tapped widget offers the sizes it supports and Delete widget.
- A widget at full size makes the scene a full screen scene; shrinking it makes the scene combined again.
- Edits stay in the editor until Add or Save, which the Deck saves whole or not at all; ✕ drops them. Deleting a scene
  asks first.
- A save the device refuses keeps the editor and its changes, and says why: the Deck is busy, it runs as many widgets as
  it can, a widget is no longer installed or cannot be that size, the widgets do not fit the screen, or the change could
  not be saved.
- Changes made in the web UI, and widgets installed or removed, show in the list at once. Saving over a scene changed
  elsewhere since the editor opened is refused: the editor shows the scene as it is now and says so, and the owner makes
  the change again.

### See only the controls the device supports

> As a user, I want the tray to show only controls my device actually has so that nothing on screen is a dead end.

- Devices without sound hardware show no volume controls.
- Devices whose Wi-Fi is not managed directly by the system show no Wi-Fi button.
- Devices without alarms show no Alarms in Settings.
- Devices without a slot grid show no Scenes in Settings.
- The available controls are decided by the device itself; the tray never guesses.

## Constraints

- The tray renders above all scenes and widgets; only one instance exists.
- Restart and Wi-Fi actions are never a single tap: the Deck asks first.
- Bluetooth is out of scope, and so is choosing an alarm's sound or name on the Deck: the web UI keeps those.
