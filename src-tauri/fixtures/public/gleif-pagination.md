# GLEIF child-page fixtures

Recorded on 9 September 2026 from the public CC0 GLEIF API. The four JSON files retain the provider response bytes. Page one requests `page[size]=2&page[number]=1` at `https://api.gleif.org/api/v1/lei-records/HWUPKR0MPOU8FGXBT394/direct-children`; later pages follow its `links.next` URL. All pages name the 9 September Golden Copy and total eight children.

The tests check the actual pagination fields, original response hashes and citations, complete offline replay, interrupted collection preservation, and removal of children only after a complete replacement. Deliberately altered variants inside tests are synthetic and are not presented as live records.

References: [GLEIF API](https://www.gleif.org/en/lei-data/gleif-api), [data terms](https://www.gleif.org/en/meta/lei-data-terms-of-use). GLEIF consolidation parent relationships are distinct from ownership percentages.
