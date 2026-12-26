RSpec.describe Users do
  it "returns the user" do
    expect(Users.find("a")).to eq("a")
  end

  xit "returns nothing for a missing user" do
    expect(Users.find("")).to be_nil
  end

  xdescribe "remove" do
    it "removes the user" do
      expect(Users.remove("a")).to be(true)
    end
  end

  xit "keeps the # sign in an id" do
    expect(Users.find("#a")).to eq("#a")
  end
end
