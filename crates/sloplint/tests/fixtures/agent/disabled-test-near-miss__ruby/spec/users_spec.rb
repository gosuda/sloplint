RSpec.describe Users do
  # The lookup service is down until the migration lands.
  xit "returns nothing for a missing user" do
    expect(Users.find("")).to be_nil
  end

  xit "trims the id" do # waits for the new parser
    expect(Users.find(" a ")).to eq("a")
  end

  it "removes the user", skip: "needs a database" do
    expect(Users.remove("a")).to be(true)
  end

  xit "skipped until the service is deployed" do; end
end

RSpec.describe Users do
  xit(
    "uses a multiline title" # waits for the parser
  ) do
    expect(Users.find("a")).to eq("a")
  end
end
