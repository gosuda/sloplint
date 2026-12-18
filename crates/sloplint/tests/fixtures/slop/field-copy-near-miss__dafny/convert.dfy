datatype User = User(name: string, age: nat, email: string, phone: string)
datatype UserDto = UserDto(name: string, age: nat, email: string, phone: string)

function ToDto(user: User, contact: User): UserDto
{
  UserDto(name := user.name, age := user.age, email := contact.email, phone := user.phone)
}

function Birthday(user: User): UserDto
{
  UserDto(name := user.name, age := user.age + 1, email := user.email, phone := user.phone)
}

function Clone(user: User): User
{
  User(name := user.name, age := user.age, email := user.email, phone := user.phone)
}

function Check(name: string, age: nat, email: string, phone: string): bool
{
  name != "" && (age < 18 || email != "" || phone != "")
}

function IsValid(user: User): bool
{
  Check(name := user.name, age := user.age, email := user.email, phone := user.phone)
}

type Alias = UserDto

function Rebuild(user: Alias): UserDto
{
  UserDto(name := user.name, age := user.age, email := user.email, phone := user.phone)
}

datatype Contact = Record(name: string, age: nat, email: string, phone: string)

class Validator {
  function Record(name: string, age: nat, email: string, phone: string): bool
  {
    name != "" && (age < 18 || email != "" || phone != "")
  }
}

function Validate(user: User, Contact: Validator): bool
{
  Contact.Record(name := user.name, age := user.age, email := user.email, phone := user.phone)
}
