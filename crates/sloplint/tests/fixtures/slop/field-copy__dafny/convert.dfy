datatype User = User(name: string, age: nat, email: string, phone: string)
datatype UserDto = UserDto(name: string, age: nat, email: string, phone: string)

function ToDto(user: User): UserDto
{
  UserDto(name := user.name, age := user.age, email := user.email, phone := user.phone)
}

datatype Contact = Record(phone: string, name: string, email: string, age: nat)

function ToContact(user: User): Contact
{
  Contact.Record(name := user.name, age := user.age, email := (user.email), phone := user.phone)
}
