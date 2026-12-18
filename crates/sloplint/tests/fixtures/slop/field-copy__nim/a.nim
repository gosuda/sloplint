type
  User = object
    name, email, phone, city: string
  Contact = object
    name, email, phone, city: string

proc toContact*(src: User): Contact =
  Contact(name: src.name, email: src.email, phone: src.phone, city: src.city)

type Envelope = object
  raw: User

proc unwrap*(src: Envelope): Contact =
  Contact(name: src.raw.name, email: src.raw.email, phone: src.raw.phone, city: src.raw.city)
