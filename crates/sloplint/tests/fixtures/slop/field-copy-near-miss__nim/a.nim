type
  User = object
    name, email, phone, city: string
  Contact = object
    name, email, phone, city: string

proc toContact*(src: User, home: User): Contact =
  Contact(name: src.name, email: src.email, phone: home.phone, city: home.city)

proc configure*(src: User) =
  discard initContact(name = src.name, email = src.email, phone = src.phone, city = src.city)

proc initContact(name, email, phone, city: string): Contact =
  Contact(name: name, email: email, phone: phone, city: city)
