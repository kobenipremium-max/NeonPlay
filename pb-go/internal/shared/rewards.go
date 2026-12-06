package shared

const MatchExpMultiplier = 25
const MatchGoldMultiplier = 25
const ItemPriceMultiplier = 1

// ItemPrice keeps zero and the shop's unsellable-price sentinel intact.
func ItemPrice(price int) int {
	if price <= 1 {
		return price
	}
	return price * ItemPriceMultiplier
}
