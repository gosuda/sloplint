package storefront

import catalog "../foreign"

Listing :: catalog.Entry
count :: proc(items: []Listing) -> int {
	return len(items)
}
