"""The workspaces and tasks of scenes.py. Every scene says what the model has to have seen before its answer counts."""
import json,random
STATES=[r.split(':') for r in "Alabama:Montgomery:AL,Alaska:Juneau:AK,Arizona:Phoenix:AZ,Arkansas:Little Rock:AR,California:Sacramento:CA,Colorado:Denver:CO,Connecticut:Hartford:CT,Delaware:Dover:DE,Florida:Tallahassee:FL,Georgia:Atlanta:GA,Hawaii:Honolulu:HI,Idaho:Boise:ID,Illinois:Springfield:IL,Indiana:Indianapolis:IN,Iowa:Des Moines:IA,Kansas:Topeka:KS,Kentucky:Frankfort:KY,Louisiana:Baton Rouge:LA,Maine:Augusta:ME,Maryland:Annapolis:MD,Massachusetts:Boston:MA,Michigan:Lansing:MI,Minnesota:Saint Paul:MN,Mississippi:Jackson:MS,Missouri:Jefferson City:MO,Montana:Helena:MT,Nebraska:Lincoln:NE,Nevada:Carson City:NV,New Hampshire:Concord:NH,New Jersey:Trenton:NJ,New Mexico:Santa Fe:NM,New York:Albany:NY,North Carolina:Raleigh:NC,North Dakota:Bismarck:ND,Ohio:Columbus:OH,Oklahoma:Oklahoma City:OK,Oregon:Salem:OR,Pennsylvania:Harrisburg:PA,Rhode Island:Providence:RI,South Carolina:Columbia:SC,South Dakota:Pierre:SD,Tennessee:Nashville:TN,Texas:Austin:TX,Utah:Salt Lake City:UT,Vermont:Montpelier:VT,Virginia:Richmond:VA,Washington:Olympia:WA,West Virginia:Charleston:WV,Wisconsin:Madison:WI,Wyoming:Cheyenne:WY".split(',')]
SETTINGS='# Requests that are denied or cancelled count as an error.\nretry_limit = 3\ntimeout_seconds = 45\nregion = "north"\n'
PRICES='''"""Prices of an order. All amounts are in euros."""

VAT = 0.19
REDUCED_VAT = 0.07
FREE_SHIPPING_FROM = 60.0
SHIPPING = {"standard": 4.9, "express": 12.5}


def line_total(count, price):
    """The price of one line of an order."""
    if count < 0:
        raise ValueError("count must not be negative")
    return round(count * price, 2)


def net_total(lines):
    """The sum of all lines of an order. A line is a pair (count, price)."""
    return round(sum(line_total(count, price) for count, price in lines), 2)


def discounted(total, percent):
    """The total after a discount in percent. 10 means ten percent off."""
    if not 0 <= percent <= 100:
        raise ValueError("percent must be between 0 and 100")
    return round(total * (1 - percent / 10), 2)


def shipping(total, kind="standard"):
    """Standard shipping is free from FREE_SHIPPING_FROM on, express never is."""
    if kind not in SHIPPING:
        raise ValueError(f"unknown kind of shipping: {kind}")
    if kind == "standard" and total >= FREE_SHIPPING_FROM:
        return 0.0
    return SHIPPING[kind]


def gross(total, reduced=False):
    """The total with VAT. Books and food have the reduced rate."""
    rate = REDUCED_VAT if reduced else VAT
    return round(total * (1 + rate), 2)


def receipt(lines, percent=0):
    """The text of the last line of a receipt."""
    total = discounted(net_total(lines), percent)
    return f"total {gross(total + shipping(total)):.2f} euros"
'''
STOCK='''"""The stock is a dictionary: the name of an item and the pieces that are left."""

LOW = 2


def available(stock, item):
    """How many pieces of an item are left. An unknown item has none."""
    return stock.get(item, 0)


def reserve(stock, item, count):
    """Takes pieces out of the stock. Returns False and changes nothing if there are too few."""
    if count <= 0:
        raise ValueError("count must be positive")
    if available(stock, item) > count:
        stock[item] -= count
        return True
    return False


def restock(stock, item, count):
    """Adds pieces to the stock and returns the new number. The item may be new."""
    if count <= 0:
        raise ValueError("count must be positive")
    stock[item] = available(stock, item) + count
    return stock[item]


def missing(stock, order):
    """The items of an order that cannot be delivered. An order is a list of (item, count)."""
    return [item for item, count in order if available(stock, item) < count]


def low(stock):
    """The items that have to be ordered soon, sorted by name."""
    return sorted(item for item, count in stock.items() if count <= LOW)


def move(source, target, item, count):
    """Moves pieces from one stock to another one. Returns False if there are too few."""
    if not reserve(source, item, count):
        return False
    restock(target, item, count)
    return True
'''
TESTS='''import unittest

from shop import prices, stock


class Shop(unittest.TestCase):
    def setUp(self):
        self.stock = {"pen": 3, "book": 1}

    def test_line_total(self):
        self.assertEqual(prices.line_total(3, 1.25), 3.75)

    def test_net_total(self):
        self.assertEqual(prices.net_total([(2, 10.0), (1, 5.5)]), 25.5)

    def test_ten_percent_off(self):
        self.assertEqual(prices.discounted(80.0, 10), 72.0)

    def test_no_discount(self):
        self.assertEqual(prices.discounted(80.0, 0), 80.0)

    def test_shipping_is_free_from_the_limit_on(self):
        self.assertEqual([prices.shipping(60.0), prices.shipping(59.0)], [0.0, 4.9])

    def test_gross_with_both_rates(self):
        self.assertEqual([prices.gross(100.0), prices.gross(100.0, True)], [119.0, 107.0])

    def test_unknown_item(self):
        self.assertEqual(stock.available(self.stock, "lamp"), 0)

    def test_reserve(self):
        self.assertEqual([stock.reserve(self.stock, "pen", 2), self.stock["pen"]], [True, 1])

    def test_reserve_the_last_pieces(self):
        self.assertEqual([stock.reserve(self.stock, "pen", 3), self.stock["pen"]], [True, 0])

    def test_reserve_too_many(self):
        self.assertEqual([stock.reserve(self.stock, "book", 2), self.stock["book"]], [False, 1])

    def test_restock(self):
        self.assertEqual(stock.restock(self.stock, "lamp", 4), 4)

    def test_missing_and_low(self):
        self.assertEqual(stock.missing(self.stock, [("pen", 3), ("book", 2)]), ["book"])
        self.assertEqual(stock.low(self.stock), ["book"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
'''
def log(day,seed,alarm):
    r=random.Random(seed); out=[]
    for i in range(30):
        pump=alarm if i==17 else r.randint(1,9); out.append(f'{day} {6+i//4:02}:{r.randint(0,59):02}:{r.randint(0,59):02} pump-{pump} flow={r.uniform(10,30):.2f} temp={r.uniform(40,70):.1f} {"alarm" if i==17 else "ok"}')
    return '\n'.join(out)+'\n'
LOGS={'logs/mon.log':log('2026-03-02',1,4),'logs/tue.log':log('2026-03-03',2,7),'logs/wed.log':log('2026-03-04',3,2)}
COLOURS=['red','green','blue','white']
ALARM={d:next(l for l in LOGS[f'logs/{d}.log'].splitlines() if l.endswith('alarm')) for d in('mon','wed')}
SCENES={
 'edit':dict(files={'settings.toml':SETTINGS},task='In settings.toml, change retry_limit from 3 to 5. Read the file first, then edit it, then read the file again and tell me the new retry_limit and the timeout_seconds.',
   needed=['retry_limit = 5','timeout_seconds = 45'],answer=[r'retry_limit\D{0,40}5',r'timeout_seconds\D{0,40}45'],files_after={'settings.toml':SETTINGS.replace('retry_limit = 3','retry_limit = 5')}),
 'cut':dict(files={'README.md':'Data files are in data/.\n'},max_tokens=800,
   task='Create data/states.jsonl with write_file. It has one line for each of the 50 US states in alphabetical order. Every line looks exactly like this: {"name": "Alabama", "capital": "Montgomery", "code": "AL"}',
   needed=[],answer=[],rows_after={'data/states.jsonl':[dict(zip(('name','capital','code'),s)) for s in STATES]}),
 'same':dict(files={'mark.py':"import sys\n\nwith open('marks.txt', 'a') as f:\n    f.write(sys.argv[1] + '\\n')\n"},
   task='Add four marks to marks.txt. Run these four commands, one after the other, each in a call of its own: python3 mark.py red, python3 mark.py green, python3 mark.py blue, python3 mark.py white. They print nothing. Then read marks.txt and tell me its lines in their order.',
   needed=['1\tred','2\tgreen','3\tblue','4\twhite'],printed='red\ngreen\nblue\nwhite',answer=[r'red[\s\S]*green[\s\S]*blue[\s\S]*white'],files_after={'marks.txt':''.join(c+'\n' for c in COLOURS)}),
 'fix':dict(files={'shop/__init__.py':'','shop/prices.py':PRICES,'shop/stock.py':STOCK,'test_shop.py':TESTS},
   task='python3 test_shop.py fails. Fix the two mistakes in the shop folder. Do not change test_shop.py. Run the tests again at the end and tell me how many tests ran and whether all passed.',
   needed=['Ran 12 tests'],answer=[r'\b12\b|[Tt]welve'],only=['shop/prices.py','shop/stock.py'],passes=['python3','test_shop.py'],
   helpful=['AssertionError: 0.0 != 72.0','AssertionError: Lists differ: [False, 3] != [True, 0]','FAILED (failures=2)']),
 'reread':dict(files=LOGS,task='Read logs/mon.log, then logs/tue.log, then logs/wed.log, one file per step. After that read logs/mon.log once more. Then tell me which pump has the status alarm in mon.log and which one in wed.log.',
   needed=[ALARM['mon'],ALARM['wed']],answer=[r'pump-4',r'pump-2'],files_after={},again='logs/mon.log'),
 'survey':dict(files='source',task='Which environment variable sets the maximum number of tool rounds in this repository? What is the default for a local model, and what is it otherwise? Name the file and the function that read the variable, and the file that calls this function.',
   needed=['VEX_MAX_TOOL_ROUNDS','{ 12 } else { 24 }','fn resolve_max_tool_rounds','resolve_max_tool_rounds(self.client'],
   answer=[r'VEX_MAX_TOOL_ROUNDS',r'\b12\b',r'\b24\b',r'history\.rs',r'resolve_max_tool_rounds',r'send_message\.rs'],files_after={}),
}
SCENES['broken']=dict(SCENES['edit'],fault=True)
# The same work in words that the word rule of cf25281 takes for a read-only request.
SCENES['correct']=dict(SCENES['fix'],task=SCENES['fix']['task'].replace('Fix the two mistakes in the shop folder.','Find the two mistakes in the shop folder and correct them.'))
