# Weather

On the bar: the sky and the temperature, from Open-Meteo (free, non-commercial). Middle click changes the unit.

- Click: now with the wind, the next 8 hours, 7 days, and a map with the rain and clouds of the next 8 hours going
  round, with a line that says the time and can be dragged; it waits 3 s after that. Asked for only when opened.
- The map is OpenStreetMap's squares (their tile usage policy: what's viewed only, credit shown), grey and darkened. They
  learn about which 200 km someone is in. Open-Meteo counts each of the 96 points of the rain as a call.
- Settings: a place (name or `latitude, longitude`), or finding it by the address on the internet (geojs.io, off at
  first), and the unit.
- Asks every 15 minutes, only while it shows and there's a place. Only coordinates rounded to about a kilometre leave
  the PC, or the typed name.
- Uses the internet. Nothing private to Quartz: it builds as a widget of anyone's.
- `answers.rs`: what's asked and what answers mean. `forecast.rs`: the thread that asks. `detail.rs`, `map.rs`, `sheet.rs`: the flyout. `lib.rs`: the widget.
