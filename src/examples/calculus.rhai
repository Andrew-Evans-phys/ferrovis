// The divergence and the curl of one field.
// It flows out of some places, into others, and turns.
clear();
add("Block");
vectors.x = "sin(x) - y/3";
vectors.y = "sin(y) + x/3";
vectors.z = "cos(x)";
vectors.source = "Typed F";
vectors.inside = "Nothing";
vectors.surface = "Arrows";
vectors.on = true;

print("The field alone");
vectors.color = "Nothing";
wait(3);

print("Its divergence: high where it flows out, low where it flows in");
vectors.color = "Divergence";
wait(4);

print("The size of its curl: how fast it turns");
vectors.color = "Curl";
wait(4);

print("The curl itself: arrows along the axis of the turning");
vectors.source = "Curl of F";
