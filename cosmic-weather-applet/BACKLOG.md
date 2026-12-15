# Backlog

* [ ] The place you are in, found through GeoClue, as a place of its own in the list.
* [ ] Translations. libcosmic applets use fluent (`i18n-embed`); the strings are in `view/`,
  `panel.rs` and the labels of `cosmic-weather-core`. German, French and Italian first, as
  MeteoSwiss's warnings come in them.
* [ ] Humidity, the UV index and the felt temperature for Swiss places. MeteoSwiss's local
  forecast has none of them; Open-Meteo's ICON-CH has.
* [ ] A notification when a warning of level 3 or more starts for the place shown.
* [ ] The rain radar of the next hours, as MeteoSwiss's app shows it.
* [ ] A row for the wind in the hourly chart: arrows by direction, sized by speed.
* [ ] Paint the sky off the event loop. Painting one for an overcast sky takes about 70 ms when
  the popup opens; a frame after that takes about 1 ms.
* [ ] Air quality and pollen, which Open-Meteo has for Europe.
