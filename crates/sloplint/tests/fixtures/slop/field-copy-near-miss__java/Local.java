record Account(String name, int age, String email, String phone) {}
record AccountDto(String name, int age, String email, String phone) {}

class Local {
    Object localType(Account account) {
        class AccountDto {
            AccountDto(String phone, int age, String name, String email) {}
        }
        return new AccountDto(account.name(), account.age(), account.email(), account.phone());
    }
}
