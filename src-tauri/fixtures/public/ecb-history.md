# ECB historical CSV fixture

Recorded on 9 September 2026 from the official ECB SDMX API:

`https://data-api.ecb.europa.eu/service/data/EXR/D.USD+GBP.EUR.SP00.A?startPeriod=2026-04-01&endPeriod=2026-04-08&format=csvdata`

The file retains the provider's CSV response bytes. It contains daily GBP/EUR and USD/EUR reference quotes for 1, 2, 7 and 8 April 2026. Good Friday, Easter Monday and the weekend have no observations. Financial values remain decimal strings.

The native historical connector now validates the requested daily series against this fixture, including complete publication-day coverage. Period-average comparisons use its unrounded quote strings and cite every contributing observation. The full currency-disagreement review and export workflow remains unfinished. [Official API documentation](https://data.ecb.europa.eu/help/api/data), [ECB exchange-rate methodology](https://www.ecb.europa.eu/stats/policy_and_exchange_rates/euro_reference_exchange_rates/html/index.en.html), [TARGET closing days](https://www.ecb.europa.eu/ecb/contacts/working-hours/html/index.en.html), [ECB data terms](https://www.ecb.europa.eu/services/using-our-site/disclaimer/html/index.en.html). ECB data is freely available; modified calculations must be labeled as such.
