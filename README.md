# Focus Timer for VioletOS

Choose a preset and tap **Start focus**. The dot-matrix dial shows the time remaining. When the session ends, choose **Start break** or **Skip break**. The next focus session starts when you’re ready.

<img src="focus.png" width="205" alt="Light Elfenbein countdown with 17 minutes and 42 seconds left"> <img src="break.png" width="205" alt="Break countdown in dark mode"> <img src="custom.png" width="205" alt="Custom session set to 37 minutes of focus and an 8-minute break">

## Sessions

- **25 / 5** pairs 25 minutes of focus with a 5-minute break. **50 / 10** doubles both. **15 min** is a single focus session.
- **Custom** sets focus from 1 to 99 minutes and the break from 0 to 60 minutes. Zero skips the break.
- **Pause** and **Resume** preserve the exact time left. **Reset** cancels the current session. Preset changes stay disabled during a running or paused session.
- Violet’s touch signals mark start, pause and completion when enabled. A completion while the app is away gives feedback on return. The app has no background alarm.

## Progress and storage

The summary shows today’s completed focus sessions, the current streak in days and the lifetime count. The seven dots mark days with at least one completed focus session. The outlined dot is today. A streak through yesterday stays active while you work toward today’s first session. Breaks and canceled sessions earn no credit.

The timer uses monotonic elapsed time across app interruptions and relaunches. It credits the scheduled finish day in the city set when the session started or resumed. If the app reopens after midnight, an expired session is counted once. If system uptime has reset below its saved value, the timer uses the wall clock to recover the remaining time. A reboot whose new uptime has already passed the saved value can’t be distinguished from an uninterrupted run.

Timer state, the custom preset and daily counts share a checksummed snapshot at `/data/focus/timer`. A new snapshot is written and synced before replacing the previous one. The app offers a retry if saving fails and preserves unreadable history. It requests no additional capabilities.

## Build and test

Place this repository at `apps/focus` in a Violet Agent Rust workspace. From the workspace root run

```sh
cargo test --offline -p focus
./build focus
```

The 12 host tests cover state transitions, relaunch, exact midnight boundaries, daylight saving time, clock adjustments, streaks, failed saves and the real Faceplate controls. To capture the SDK screens, set `FOCUS_RENDER` to an existing directory before running tests.

The screenshots are host renders with example session history. The AArch64 package passed Violet’s build checks. Haptics and device sleep behavior remain unverified on a physical phone.

Built by [@padresb](https://github.com/padresb) for [Immortal-Protocols/VioletOS#178](https://github.com/Immortal-Protocols/VioletOS/issues/178).
