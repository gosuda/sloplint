record Member(String name, int age, String email, String phone) {}
record MemberDto(String name, int age, String email, String phone) {}

class Inherited extends Base {
    Object inherited(Member member) {
        return new MemberDto(member.name(), member.age(), member.email(), member.phone());
    }
}
