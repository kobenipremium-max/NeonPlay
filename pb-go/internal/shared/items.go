package shared

const (
	ItemCatNone      = 0
	ItemCatWeapon    = 1
	ItemCatCharacter = 2
	ItemCatCoupon    = 3
	ItemCatNewItem   = 4
	ItemCatEmoticon  = 5
)

const (
	ItemEquipDurable   = 1
	ItemEquipTemporary = 2
	ItemEquipPermanent = 3
	ItemEquipCafePC    = 4
)

// GetIDStatics implements ComDiv.GetIdStatics(Id, Type).
func GetIDStatics(id, typ int) int {
	switch typ {
	case 1:
		return id / 100000
	case 2:
		return (id % 100000) / 1000
	case 3:
		return id % 1000
	case 4:
		return (id % 10000000) / 100000
	case 5:
		return id / 1000
	default:
		return 0
	}
}

// GetItemCategory implements ComDiv.GetItemCategory.
func GetItemCategory(itemID int) int {
	s1 := GetIDStatics(itemID, 1)
	s4 := GetIDStatics(itemID, 4)
	if s1 >= 1 && s1 <= 5 {
		return ItemCatWeapon
	}
	if (s1 >= 6 && s1 <= 14) || s1 == 27 || (s4 >= 7 && s4 <= 14) {
		return ItemCatCharacter
	}
	if (s1 >= 16 && s1 <= 20) || s1 == 22 || s1 == 26 || (s1 >= 28 && s1 <= 29) || (s1 >= 36 && s1 <= 40) || s1 == 42 || s1 == 91 || s1 == 92 || s1 == 99 {
		return ItemCatCoupon
	}
	if s1 == 15 || (s1 >= 30 && s1 <= 35) {
		return ItemCatNewItem
	}
	if s1 == 41 {
		return ItemCatEmoticon
	}
	return ItemCatNone
}

// GenStockID returns (itemId & 0x00ffffff) | 0x40000000.
func GenStockID(itemID int) uint32 {
	return (uint32(itemID) & 0x00ffffff) | 0x40000000
}

// ValidateStockID implements ComDiv.ValidateStockId.
func ValidateStockID(itemID int) uint32 {
	s4 := GetIDStatics(itemID, 4)
	if s4 >= 7 && s4 <= 14 {
		return GenStockID(s4)
	}
	return GenStockID(itemID)
}

// IsStockID checks if objectId is within [0x40000000, 0x40ffffff].
func IsStockID(objectID int64) bool {
	return objectID >= 0x40000000 && objectID <= 0x40ffffff
}

type ItemsModel struct {
	ID       int
	Name     string
	Category int
	Equip    int
	ObjectID int64
	Count    uint32
}

func NewItemsModel(id int, name string, equip int, count uint32) *ItemsModel {
	m := &ItemsModel{
		Name:  name,
		Equip: equip,
		Count: count,
	}
	if id != 0 {
		m.SetItemID(id)
	}
	return m
}

func (m *ItemsModel) SetItemID(id int) {
	m.ID = id
	m.Category = GetItemCategory(id)
}

func (m *ItemsModel) Clone() *ItemsModel {
	if m == nil {
		return nil
	}
	cp := *m
	return &cp
}
