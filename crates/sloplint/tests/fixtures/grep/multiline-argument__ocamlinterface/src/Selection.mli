module type Selection = module type of struct
  let accepts n =
    List.mem n [
      1;
      2;
      3;
      4;
      5;
      6;
      7;
      8;
      9;
      10;
      11;
      12;
      13
    ]
end
