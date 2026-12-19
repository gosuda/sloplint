structure User where
  name : String
  age : Nat
  email : String
  phone : String

structure UserDto where
  name : String
  age : Nat
  email : String
  phone : String

def toDto (user : User) : UserDto :=
  { name := user.name, age := user.age, email := user.email, phone := user.phone }

structure Account where
  profile : User

def fromAccount (account : Account) : UserDto :=
  { name := account.profile.name, age := account.profile.age, email := account.profile.email, phone := account.profile.phone }

def fromEscaped («account» : Account) : UserDto :=
  { name := account.«profile».name, age := «account».profile.age, email := account.profile.«email», phone := account.profile.phone }
